use qkflash_core::{
    ChipDatabase, ChipDefinition, ChipSummary, DeviceSnapshot, FlashKind, OperationPlan,
    OperationProgress, PipelineOperation, PipelineRequest, PresenceEvent, ProgrammerClient,
    ProjectRecipe, ValidationReport, build_operation_plan, default_transport, programmer_present,
    spawn_presence_watcher,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, State};

struct BackendState {
    database: ChipDatabase,
    programmer: Arc<Mutex<ProgrammerClient>>,
    abort_requested: Arc<AtomicBool>,
    last_report: Mutex<Option<PipelineResult>>,
}

/// Keep progress notifications useful without turning every 32 KiB transfer
/// into a frontend event.  The transport can complete hundreds of transfers
/// per second; emitting all of them needlessly wakes the Tauri event loop and
/// causes Vue to repaint more often than a user can perceive.
#[derive(Default)]
struct ProgressThrottle {
    last_emit: Option<Instant>,
}

impl ProgressThrottle {
    fn emit(&mut self, app: &AppHandle, progress: OperationProgress) {
        let finished = progress.total == 0 || progress.completed >= progress.total;
        let due = self
            .last_emit
            .map_or(true, |last| last.elapsed() >= Duration::from_millis(75));
        if finished || due {
            self.last_emit = Some(Instant::now());
            let _ = app.emit("operation-progress", progress);
        }
    }
}

impl BackendState {
    fn new() -> Result<Self, String> {
        let abort_requested = Arc::new(AtomicBool::new(false));
        Ok(Self {
            database: ChipDatabase::embedded().map_err(|error| error.to_string())?,
            programmer: Arc::new(Mutex::new(ProgrammerClient::with_abort_flag(
                default_transport(),
                abort_requested.clone(),
            ))),
            abort_requested,
            last_report: Mutex::new(None),
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppSnapshot {
    product_name: &'static str,
    version: &'static str,
    nor_count: usize,
    nand_count: usize,
    programmable_count: usize,
    device: DeviceSnapshot,
    capabilities: DeviceCapabilities,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceCapabilities {
    capability_bits: u32,
    max_payload: u32,
    max_qspi_khz: u32,
    protocol_version: u8,
    profile_version: u8,
    voltage_probe: bool,
    skip_blank_pages: bool,
    usb_benchmark: bool,
    flash_stream: bool,
}

impl DeviceCapabilities {
    fn from_client(programmer: &ProgrammerClient) -> Self {
        Self {
            capability_bits: programmer.capabilities.capability_bits,
            max_payload: programmer.capabilities.max_payload,
            max_qspi_khz: programmer.capabilities.max_qspi_khz,
            protocol_version: programmer.capabilities.protocol_version,
            profile_version: programmer.capabilities.profile_version,
            voltage_probe: programmer.specified_voltage_probe_supported(),
            skip_blank_pages: programmer.flash_skip_blank_pages_supported(),
            usb_benchmark: programmer.usb_benchmark_supported(),
            flash_stream: programmer.flash_stream_supported(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChipQuery {
    kind: Option<FlashKind>,
    #[serde(default)]
    programmable_only: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigureRequest {
    model: String,
    #[serde(default = "default_true")]
    adaptive: bool,
    #[serde(default = "default_frequency")]
    maximum_clock_khz: u32,
    #[serde(default = "default_bus_width")]
    preferred_width: u8,
    #[serde(default = "default_stability_reads")]
    stability_reads: u8,
    #[serde(default = "default_true")]
    internal_ecc: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageInfo {
    path: PathBuf,
    file_name: String,
    size: u64,
    crc32: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipelineStageEvent {
    id: String,
    /// Human-readable stage name (e.g. "Program foo.bin"). Kept separate from
    /// `message`, which carries short status text like "Stage started".
    label: String,
    state: String,
    completed: u64,
    total: u64,
    duration_ms: u64,
    message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipelineStageResult {
    id: String,
    label: String,
    state: String,
    duration_ms: u64,
    message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipelineResult {
    status: String,
    operation: PipelineOperation,
    started_at_ms: u64,
    finished_at_ms: u64,
    duration_ms: u64,
    bytes_processed: u64,
    average_bytes_per_second: u64,
    input_path: Option<PathBuf>,
    output_path: Option<PathBuf>,
    expected_id: String,
    detected_id: String,
    measured_voltage_mv: u32,
    selected_voltage_mv: u32,
    clock_khz: u32,
    read_width: u8,
    program_width: u8,
    nand_ecc_enabled: Option<bool>,
    bad_blocks: Vec<u32>,
    stages: Vec<PipelineStageResult>,
    warnings: Vec<String>,
    message: String,
    error: Option<String>,
    error_code: Option<String>,
    error_details: Option<Value>,
}

#[derive(Debug, Clone)]
struct DataSegment {
    physical_address: u32,
    logical_offset: u64,
    length: u32,
}

fn default_true() -> bool {
    true
}
fn default_frequency() -> u32 {
    72_000
}
fn default_bus_width() -> u8 {
    4
}
fn default_stability_reads() -> u8 {
    3
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[tauri::command]
fn get_app_snapshot(state: State<'_, BackendState>) -> Result<AppSnapshot, String> {
    let programmer = state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    let chips = state.database.all();
    Ok(AppSnapshot {
        product_name: "QKFlash",
        version: env!("CARGO_PKG_VERSION"),
        nor_count: chips
            .iter()
            .filter(|chip| chip.kind == FlashKind::Nor)
            .count(),
        nand_count: chips
            .iter()
            .filter(|chip| chip.kind == FlashKind::Nand)
            .count(),
        programmable_count: chips.iter().filter(|chip| chip.programmable).count(),
        device: programmer.snapshot.clone(),
        capabilities: DeviceCapabilities::from_client(&programmer),
    })
}

#[tauri::command]
fn list_chips(query: ChipQuery, state: State<'_, BackendState>) -> Vec<ChipSummary> {
    state
        .database
        .summaries(query.kind, query.programmable_only)
}

#[tauri::command]
fn connect_programmer(state: State<'_, BackendState>) -> Result<DeviceSnapshot, String> {
    state.abort_requested.store(false, Ordering::SeqCst);
    state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?
        .connect()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn disconnect_programmer(state: State<'_, BackendState>) -> Result<DeviceSnapshot, String> {
    state.abort_requested.store(true, Ordering::SeqCst);
    let mut programmer = state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer.disconnect();
    Ok(programmer.snapshot.clone())
}

#[tauri::command]
fn ping_programmer(state: State<'_, BackendState>) -> Result<DeviceSnapshot, String> {
    let mut programmer = state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    Ok(programmer.poll_connection())
}

#[tauri::command]
fn programmer_is_present() -> bool {
    programmer_present()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgrammerPresence {
    present: bool,
}

#[tauri::command]
fn release_flash(state: State<'_, BackendState>) -> Result<DeviceSnapshot, String> {
    let mut programmer = state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer
        .release_flash()
        .map_err(|error| error.to_string())?;
    Ok(programmer.snapshot.clone())
}

#[tauri::command]
async fn configure_chip(
    request: ConfigureRequest,
    state: State<'_, BackendState>,
) -> Result<DeviceSnapshot, String> {
    /* Adaptive bus tuning can run several stability reads; keep it off the
     * async/UI worker so Detect/select-chip does not freeze the window. */
    let chip = state
        .database
        .by_name(&request.model)
        .ok_or_else(|| format!("SPI chip {} is not in the database", request.model))?
        .clone();
    if !chip.programmable {
        return Err(format!(
            "{} is identification-only: {}",
            chip.name, chip.support_reason
        ));
    }
    let programmer = state.programmer.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut programmer = programmer
            .lock()
            .map_err(|_| "programmer state is poisoned")?;
        programmer.clear_abort();
        programmer
            .configure_chip_with_ecc(
                &chip,
                request.adaptive,
                request.maximum_clock_khz,
                request.preferred_width,
                request.stability_reads,
                request.internal_ecc,
                true,
            )
            .map_err(|error| error.to_string())?;
        programmer
            .refresh_target_state()
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("configure worker failed: {error}"))?
}

#[tauri::command]
fn probe_id(state: State<'_, BackendState>) -> Result<String, String> {
    let id = state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?
        .probe_id()
        .map_err(|error| error.to_string())?;
    Ok(format_id(&id))
}

#[tauri::command]
async fn scan_bad_blocks(state: State<'_, BackendState>) -> Result<Vec<u32>, String> {
    /* Firmware walks every block marker; large NAND maps can take seconds. */
    let programmer = state.programmer.clone();
    tauri::async_runtime::spawn_blocking(move || {
        programmer
            .lock()
            .map_err(|_| "programmer state is poisoned")?
            .scan_bad_blocks()
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("bad-block scan worker failed: {error}"))?
}

#[tauri::command]
async fn inspect_image(path: PathBuf) -> Result<ImageInfo, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_image_blocking(path, true))
        .await
        .map_err(|error| error.to_string())?
}

fn inspect_image_blocking(path: PathBuf, with_crc: bool) -> Result<ImageInfo, String> {
    let mut file = File::open(&path).map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    let crc32 = if with_crc {
        format!("{:08X}", crc32_stream(&mut file)?)
    } else {
        "—".into()
    };
    Ok(ImageInfo {
        file_name: path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image.bin")
            .to_string(),
        path,
        size,
        crc32,
    })
}

#[tauri::command]
fn read_file_range(path: PathBuf, offset: u64, length: u32) -> Result<Vec<u8>, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    if offset > size {
        return Err("file offset exceeds image size".into());
    }
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| error.to_string())?;
    let read_length = (length as u64).min(1024 * 1024).min(size - offset) as usize;
    let mut bytes = vec![0u8; read_length];
    file.read_exact(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

/* Buffer edits go straight to the backing file so that a 128 MiB working set
 * never has to live in the webview. */
#[tauri::command]
fn write_file_range(path: PathBuf, offset: u64, bytes: Vec<u8>) -> Result<ImageInfo, String> {
    if bytes.is_empty() {
        return inspect_image_blocking(path, false);
    }
    let mut file = OpenOptions::new()
        .write(true)
        .open(&path)
        .map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    if offset + bytes.len() as u64 > size {
        return Err("edit range exceeds the buffer size".into());
    }
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| error.to_string())?;
    file.write_all(&bytes).map_err(|error| error.to_string())?;
    file.flush().map_err(|error| error.to_string())?;
    /* Skip a full-file CRC after every keystroke — that used to freeze the UI
     * for tens of seconds on large images. Size/name are enough here. */
    inspect_image_blocking(path, false)
}

#[tauri::command]
async fn fill_file_range(
    path: PathBuf,
    offset: u64,
    length: u64,
    value: u8,
) -> Result<ImageInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        fill_file_range_blocking(path, offset, length, value)
    })
    .await
    .map_err(|error| format!("fill worker failed: {error}"))?
}

fn fill_file_range_blocking(
    path: PathBuf,
    offset: u64,
    length: u64,
    value: u8,
) -> Result<ImageInfo, String> {
    if length == 0 {
        return inspect_image_blocking(path, false);
    }
    let mut file = OpenOptions::new()
        .write(true)
        .open(&path)
        .map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    if offset + length > size {
        return Err("fill range exceeds the buffer size".into());
    }
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| error.to_string())?;
    let chunk = vec![value; (1024 * 1024u64).min(length) as usize];
    let mut remaining = length;
    while remaining > 0 {
        let count = remaining.min(chunk.len() as u64) as usize;
        file.write_all(&chunk[..count])
            .map_err(|error| error.to_string())?;
        remaining -= count as u64;
    }
    file.flush().map_err(|error| error.to_string())?;
    inspect_image_blocking(path, false)
}

/* Streaming search so that patterns spanning chunk boundaries still match. */
#[tauri::command]
async fn find_in_file(
    path: PathBuf,
    start: u64,
    pattern: Vec<u8>,
    backwards: bool,
) -> Result<Option<u64>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        find_in_file_blocking(path, start, pattern, backwards)
    })
    .await
    .map_err(|error| format!("search worker failed: {error}"))?
}

fn find_in_file_blocking(
    path: PathBuf,
    start: u64,
    pattern: Vec<u8>,
    backwards: bool,
) -> Result<Option<u64>, String> {
    if pattern.is_empty() {
        return Err("search pattern is empty".into());
    }
    let mut file = File::open(&path).map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    if pattern.len() as u64 > size {
        return Ok(None);
    }
    let overlap = pattern.len() as u64 - 1;
    let window = 1024 * 1024u64;
    if backwards {
        let mut end = start.min(size);
        while end > 0 {
            let from = end.saturating_sub(window);
            let take = (end - from + overlap).min(size - from) as usize;
            file.seek(SeekFrom::Start(from))
                .map_err(|error| error.to_string())?;
            let mut buffer = vec![0u8; take];
            file.read_exact(&mut buffer)
                .map_err(|error| error.to_string())?;
            if let Some(index) = buffer
                .windows(pattern.len())
                .rposition(|candidate| candidate == pattern.as_slice())
            {
                let hit = from + index as u64;
                if hit < start {
                    return Ok(Some(hit));
                }
            }
            end = from;
        }
        return Ok(None);
    }
    let mut from = start.min(size);
    while from < size {
        let take = (window + overlap).min(size - from) as usize;
        file.seek(SeekFrom::Start(from))
            .map_err(|error| error.to_string())?;
        let mut buffer = vec![0u8; take];
        file.read_exact(&mut buffer)
            .map_err(|error| error.to_string())?;
        if let Some(index) = buffer
            .windows(pattern.len())
            .position(|candidate| candidate == pattern.as_slice())
        {
            return Ok(Some(from + index as u64));
        }
        if take as u64 <= overlap {
            break;
        }
        from += take as u64 - overlap;
    }
    Ok(None)
}

#[tauri::command]
async fn copy_file(source: PathBuf, destination: PathBuf) -> Result<ImageInfo, String> {
    tauri::async_runtime::spawn_blocking(move || copy_file_blocking(source, destination))
        .await
        .map_err(|error| format!("copy worker failed: {error}"))?
}

fn copy_file_blocking(source: PathBuf, destination: PathBuf) -> Result<ImageInfo, String> {
    if source == destination {
        return inspect_image_blocking(destination, true);
    }
    std::fs::copy(&source, &destination).map_err(|error| error.to_string())?;
    inspect_image_blocking(destination, true)
}

/* Backing store for a filled buffer.  Writing it to disk keeps the whole
 * host pipeline streaming, so a fill of a 128 MiB chip costs no host RAM. */
#[tauri::command]
async fn create_fill_image(path: PathBuf, size: u64, value: u8) -> Result<ImageInfo, String> {
    tauri::async_runtime::spawn_blocking(move || create_fill_image_blocking(path, size, value))
        .await
        .map_err(|error| format!("fill-image worker failed: {error}"))?
}

fn create_fill_image_blocking(path: PathBuf, size: u64, value: u8) -> Result<ImageInfo, String> {
    if size == 0 {
        return Err("fill size must be greater than zero".into());
    }
    let mut file = File::create(&path).map_err(|error| error.to_string())?;
    let chunk = vec![value; (1024 * 1024).min(size as usize)];
    let mut remaining = size;
    while remaining > 0 {
        let count = remaining.min(chunk.len() as u64) as usize;
        file.write_all(&chunk[..count])
            .map_err(|error| error.to_string())?;
        remaining -= count as u64;
    }
    file.flush().map_err(|error| error.to_string())?;
    inspect_image_blocking(path, true)
}

#[tauri::command]
fn read_memory(
    address: u32,
    length: u32,
    raw: bool,
    app: AppHandle,
    state: State<'_, BackendState>,
) -> Result<Vec<u8>, String> {
    let mut programmer = state
        .programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer.clear_abort();
    let mut progress_throttle = ProgressThrottle::default();
    programmer
        .read(address, length.min(1024 * 1024), raw, |progress| {
            progress_throttle.emit(&app, progress);
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn plan_operation(
    request: PipelineRequest,
    state: State<'_, BackendState>,
) -> Result<OperationPlan, String> {
    let chip = state
        .database
        .by_name(&request.chip_model)
        .ok_or_else(|| format!("SPI chip {} is not in the database", request.chip_model))?;
    let input_size = input_size(&request)?;
    build_operation_plan(&request, chip, input_size).map_err(|error| error.to_string())
}

#[tauri::command]
async fn execute_pipeline(
    request: PipelineRequest,
    app: AppHandle,
    state: State<'_, BackendState>,
) -> Result<PipelineResult, String> {
    /* Long flash transfers must not run on the async/UI worker — that freezes
     * the whole window for the duration of Auto/program/verify. */
    let chip = state
        .database
        .by_name(&request.chip_model)
        .ok_or_else(|| format!("SPI chip {} is not in the database", request.chip_model))?
        .clone();
    let programmer = state.programmer.clone();
    let abort_requested = state.abort_requested.clone();
    let app_handle = app.clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        execute_pipeline_blocking(request, app_handle, programmer, abort_requested, chip)
    })
    .await
    .map_err(|error| format!("pipeline worker failed: {error}"))??;

    *state
        .last_report
        .lock()
        .map_err(|_| "report state is poisoned")? = Some(result.clone());
    let _ = app.emit("pipeline-complete", &result);
    Ok(result)
}

fn execute_pipeline_blocking(
    mut request: PipelineRequest,
    app: AppHandle,
    programmer: Arc<Mutex<ProgrammerClient>>,
    abort_requested: Arc<AtomicBool>,
    chip: ChipDefinition,
) -> Result<PipelineResult, String> {
    let input_size = input_size(&request)?;
    let plan =
        build_operation_plan(&request, &chip, input_size).map_err(|error| error.to_string())?;
    abort_requested.store(false, Ordering::SeqCst);

    let started_at_ms = now_ms();
    /* UI reads land in a scratch file first; Save later picks the real path. */
    if matches!(request.operation, PipelineOperation::Read) && request.output_path.is_none() {
        request.output_path = Some(
            std::env::temp_dir().join(format!("qkflash-read-{started_at_ms}.bin")),
        );
    }
    let started = Instant::now();
    let mut stages: Vec<PipelineStageResult> = plan
        .stages
        .iter()
        .map(|stage| PipelineStageResult {
            id: stage.id.clone(),
            label: stage.label.clone(),
            state: "pending".into(),
            duration_ms: 0,
            message: String::new(),
        })
        .collect();
    let mut programmer = programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer.clear_abort();

    let execution = run_pipeline(&mut programmer, &app, &request, &chip, &plan, &mut stages);
    let finished_at_ms = now_ms();
    let duration_ms = started.elapsed().as_millis() as u64;
    let cancelled = abort_requested.load(Ordering::SeqCst)
        || execution
            .as_ref()
            .err()
            .is_some_and(|error| error.contains("cancelled"));
    let detected_id = execution.as_ref().ok().cloned().unwrap_or_default();
    if execution.is_err() {
        for stage in &mut stages {
            if stage.state == "pending" {
                stage.state = "skipped".into();
                stage.message = "Not run because an earlier stage did not complete".into();
            }
        }
    }
    let error = execution.as_ref().err().cloned();
    let error_code = error.as_deref().map(classify_pipeline_error);
    let error_details = error.as_ref().map(|message| {
        json!({
            "message": message,
            "operation": request.operation,
            "stage": stages.iter().find(|stage| stage.state == "failed" || stage.state == "cancelled").map(|stage| stage.id.clone()),
        })
    });
    if error.is_some() && request.options.release_on_complete {
        let _ = programmer.release_flash();
    }
    let snapshot = programmer.snapshot.clone();
    let bytes_processed = if error.is_none() {
        plan.effective_length
    } else {
        0
    };
    Ok(PipelineResult {
        status: if error.is_none() {
            "success"
        } else if cancelled {
            "cancelled"
        } else {
            "failed"
        }
        .into(),
        operation: request.operation,
        started_at_ms,
        finished_at_ms,
        duration_ms,
        bytes_processed,
        average_bytes_per_second: bytes_processed
            .saturating_mul(1000)
            .checked_div(duration_ms)
            .unwrap_or(0),
        input_path: request.input_path.clone(),
        output_path: request.output_path.clone(),
        expected_id: chip.jedec_hex(),
        detected_id,
        measured_voltage_mv: snapshot.measured_voltage_mv,
        selected_voltage_mv: snapshot.selected_voltage_mv,
        clock_khz: snapshot.current_clock_khz,
        read_width: snapshot.read_width,
        program_width: snapshot.program_width,
        nand_ecc_enabled: snapshot.nand_ecc_enabled,
        bad_blocks: snapshot.bad_blocks.clone(),
        stages,
        warnings: plan.warnings.clone(),
        message: error
            .clone()
            .unwrap_or_else(|| success_message(request.operation).into()),
        error,
        error_code,
        error_details,
    })
}

fn run_pipeline(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    request: &PipelineRequest,
    chip: &ChipDefinition,
    plan: &OperationPlan,
    stages: &mut [PipelineStageResult],
) -> Result<String, String> {
    let detected = execute_stage(app, stages, "preflight", || {
        if !programmer.snapshot.connected {
            return Err("programmer is not connected".into());
        }
        let id = programmer
            .configure_chip_with_ecc(
                chip,
                request.options.adaptive,
                request.options.maximum_clock_khz,
                request.options.preferred_width,
                request.options.stability_reads,
                request.options.internal_ecc,
                true,
            )
            .map_err(|error| error.to_string())?;
        let snapshot = programmer
            .refresh_target_state()
            .map_err(|error| error.to_string())?;
        if request.options.require_id_match && !id.starts_with(&chip.id) {
            return Err(format!(
                "chip ID mismatch: expected {}, got {}",
                chip.jedec_hex(),
                format_id(&id)
            ));
        }
        if snapshot.measured_voltage_mv > 0
            && snapshot.measured_voltage_mv.abs_diff(chip.voltage_mv)
                > request.options.voltage_tolerance_mv
        {
            return Err(format!(
                "target voltage mismatch: expected {} mV, measured {} mV",
                chip.voltage_mv, snapshot.measured_voltage_mv
            ));
        }
        Ok(format_id(&id))
    })?;

    let bad_blocks = if chip.kind == FlashKind::Nand {
        execute_stage(app, stages, "bad-block-scan", || {
            programmer
                .scan_bad_blocks()
                .map_err(|error| error.to_string())
        })?
    } else {
        vec![]
    };
    let segments = build_data_segments(request, chip, plan, &bad_blocks)?;

    match request.operation {
        PipelineOperation::Read => {
            execute_stage(app, stages, "read", || {
                let path = request
                    .output_path
                    .as_ref()
                    .ok_or("read scratch path was not allocated")?;
                let mut output = File::create(path).map_err(|error| error.to_string())?;
                transfer_read(
                    programmer,
                    app,
                    &segments,
                    request.options.raw,
                    &mut output,
                    plan.effective_length,
                )?;
                output.flush().map_err(|error| error.to_string())
            })?;
        }
        PipelineOperation::Program => {
            if request.options.erase_before_program {
                execute_stage(app, stages, "erase", || {
                    erase_segments(programmer, app, &segments, chip, plan)
                })?;
                if request.options.blank_check_after_erase {
                    execute_stage(app, stages, "blank-check", || {
                        blank_check_segments(
                            programmer,
                            app,
                            &segments,
                            request.options.raw,
                            chip,
                            plan,
                        )
                    })?;
                }
            }
            execute_stage(app, stages, "program", || {
                transfer_program(programmer, app, request, &segments, plan.effective_length)
            })?;
            if request.options.verify_after_program {
                execute_stage(app, stages, "verify", || {
                    transfer_verify(programmer, app, request, &segments, plan.effective_length)
                })?;
            }
        }
        PipelineOperation::Verify => {
            execute_stage(app, stages, "verify", || {
                transfer_verify(programmer, app, request, &segments, plan.effective_length)
            })?;
        }
        PipelineOperation::Erase => {
            execute_stage(app, stages, "erase", || {
                erase_segments(programmer, app, &segments, chip, plan)
            })?;
            if request.options.blank_check_after_erase {
                execute_stage(app, stages, "blank-check", || {
                    blank_check_segments(
                        programmer,
                        app,
                        &segments,
                        request.options.raw,
                        chip,
                        plan,
                    )
                })?;
            }
        }
        PipelineOperation::BlankCheck => {
            execute_stage(app, stages, "blank-check", || {
                blank_check_exact(programmer, app, &segments, request.options.raw)
            })?;
        }
    }

    execute_stage(app, stages, "finalize", || {
        if request.options.release_on_complete {
            programmer
                .release_flash()
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    })?;
    Ok(detected)
}

fn execute_stage<T>(
    app: &AppHandle,
    stages: &mut [PipelineStageResult],
    id: &str,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let started = Instant::now();
    update_stage(
        app,
        stages,
        id,
        "running",
        StageProgress {
            completed: 0,
            total: 0,
            duration_ms: 0,
        },
        "Stage started",
    );
    match action() {
        Ok(value) => {
            update_stage(
                app,
                stages,
                id,
                "success",
                StageProgress {
                    completed: 1,
                    total: 1,
                    duration_ms: started.elapsed().as_millis() as u64,
                },
                "Completed",
            );
            Ok(value)
        }
        Err(error) => {
            let state = if error.contains("cancelled") {
                "cancelled"
            } else {
                "failed"
            };
            update_stage(
                app,
                stages,
                id,
                state,
                StageProgress {
                    completed: 0,
                    total: 1,
                    duration_ms: started.elapsed().as_millis() as u64,
                },
                &error,
            );
            Err(error)
        }
    }
}

fn classify_pipeline_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if lower.contains("cancelled") {
        "cancelled"
    } else if lower.contains("voltage") {
        "voltage_mismatch"
    } else if lower.contains("jedec") || lower.contains("chip id") {
        "jedec_id_mismatch"
    } else if lower.contains("bad block") {
        "bad_block_policy"
    } else if lower.contains("transport") || lower.contains("winusb") {
        "transport_error"
    } else {
        "operation_failed"
    }
    .into()
}

/// How far a stage has come along, reported to the front end with each update.
struct StageProgress {
    completed: u64,
    total: u64,
    duration_ms: u64,
}

fn update_stage(
    app: &AppHandle,
    stages: &mut [PipelineStageResult],
    id: &str,
    state: &str,
    progress: StageProgress,
    message: &str,
) {
    let label = stages
        .iter()
        .find(|stage| stage.id == id)
        .map(|stage| stage.label.clone())
        .unwrap_or_else(|| id.into());
    if let Some(stage) = stages.iter_mut().find(|stage| stage.id == id) {
        stage.state = state.into();
        stage.duration_ms = progress.duration_ms;
        stage.message = message.into();
    }
    let _ = app.emit(
        "pipeline-stage",
        PipelineStageEvent {
            id: id.into(),
            label: label.clone(),
            state: state.into(),
            completed: progress.completed,
            total: progress.total,
            duration_ms: progress.duration_ms,
            message: message.into(),
        },
    );
    /* Drive the status/progress chrome as soon as a stage begins — otherwise
     * the UI keeps showing the previous "Starting preflight" text through a
     * long erase that only reports progress when it finishes. */
    if state == "running" {
        let _ = app.emit(
            "operation-progress",
            OperationProgress {
                operation: label.clone(),
                completed: progress.completed,
                total: progress.total,
                bytes_per_second: 0,
                message: label,
            },
        );
    }
}

fn build_data_segments(
    request: &PipelineRequest,
    chip: &ChipDefinition,
    plan: &OperationPlan,
    bad_blocks: &[u32],
) -> Result<Vec<DataSegment>, String> {
    let partition_last_block = if chip.kind == FlashKind::Nand
        && request.options.bad_block_policy == "partition-skip"
    {
        let block_size = chip.block_size.max(1) as u64;
        let partition = request
            .partitions
            .iter()
            .find(|partition| {
                request.address >= partition.start
                    && plan.end_address <= partition.start.saturating_add(partition.length)
            })
            .ok_or("operation range is not contained by a NAND partition")?;
        Some((partition.start + partition.length - 1) / block_size)
    } else {
        None
    };
    map_segments(
        chip,
        request.address,
        plan.effective_length,
        bad_blocks,
        &request.options.bad_block_policy,
        partition_last_block,
    )
}

/* Shared mapping between a logical range and the physical NAND blocks it
 * occupies.  `stop` keeps one contiguous segment and refuses bad blocks,
 * while the skipping policies walk good blocks up to the allowed limit. */
fn map_segments(
    chip: &ChipDefinition,
    address: u64,
    length: u64,
    bad_blocks: &[u32],
    policy: &str,
    partition_last_block: Option<u64>,
) -> Result<Vec<DataSegment>, String> {
    if chip.kind != FlashKind::Nand || policy == "stop" {
        if chip.kind == FlashKind::Nand {
            let block = chip.block_size.max(1) as u64;
            let first = address / block;
            let last = (address + length - 1) / block;
            if let Some(bad) = bad_blocks
                .iter()
                .find(|bad| (**bad as u64) >= first && (**bad as u64) <= last)
            {
                return Err(format!("selected range contains NAND bad block {bad}"));
            }
        }
        return Ok(vec![DataSegment {
            physical_address: address as u32,
            logical_offset: 0,
            length: length as u32,
        }]);
    }

    let block_size = chip.block_size.max(1) as u64;
    let first_block = address / block_size;
    let last_block = partition_last_block.unwrap_or(chip.total_size / block_size - 1);
    let mut remaining = length;
    let mut logical_offset = 0u64;
    let mut segments = Vec::new();
    for block in first_block..=last_block {
        if bad_blocks.contains(&(block as u32)) {
            continue;
        }
        let length = remaining.min(block_size) as u32;
        segments.push(DataSegment {
            physical_address: (block * block_size) as u32,
            logical_offset,
            length,
        });
        logical_offset += length as u64;
        remaining -= length as u64;
        if remaining == 0 {
            break;
        }
    }
    if remaining != 0 {
        return Err(format!(
            "not enough good NAND blocks; {} bytes remain unmapped",
            remaining
        ));
    }
    Ok(segments)
}

fn erase_segments(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    segments: &[DataSegment],
    chip: &ChipDefinition,
    plan: &OperationPlan,
) -> Result<(), String> {
    let mut progress_throttle = ProgressThrottle::default();
    /* Full-chip erase (and any other single planned span that matches the
     * program start) must follow plan.erase_* even when bad-block skip
     * remaps data into multiple program segments. */
    let use_plan_range = plan.erase_length >= chip.total_size
        || (segments.len() == 1 && segments[0].physical_address as u64 == plan.address);
    if use_plan_range {
        programmer
            .erase_with_progress(
                plan.erase_address as u32,
                plan.erase_length as u32,
                |progress| progress_throttle.emit(app, progress),
            )
            .map_err(|error| error.to_string())?;
        return Ok(());
    }
    let block = chip.block_size.max(1);
    let total = segments.len() as u64 * block as u64;
    emit_manual_progress(app, "Erase", 0, total, "Erasing destination blocks");
    for (index, segment) in segments.iter().enumerate() {
        programmer
            .erase_with_progress(segment.physical_address, block, |mut progress| {
                progress.completed = (index as u64) * block as u64 + progress.completed;
                progress.total = total;
                progress_throttle.emit(app, progress);
            })
            .map_err(|error| error.to_string())?;
    }
    emit_manual_progress(
        app,
        "Erase",
        total,
        total,
        "Erased destination blocks",
    );
    Ok(())
}

fn blank_check_segments(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    segments: &[DataSegment],
    raw: bool,
    chip: &ChipDefinition,
    plan: &OperationPlan,
) -> Result<(), String> {
    let use_plan_range = plan.erase_length >= chip.total_size || segments.len() == 1;
    let total = if use_plan_range {
        plan.erase_length
    } else {
        segments.len() as u64 * chip.block_size as u64
    };
    let mut base = 0u64;
    let mut progress_throttle = ProgressThrottle::default();
    for segment in segments {
        let (address, length) = if use_plan_range {
            (plan.erase_address as u32, plan.erase_length as u32)
        } else {
            (segment.physical_address, chip.block_size)
        };
        programmer
            .blank_check(address, length, raw, |mut progress| {
                progress.completed += base;
                progress.total = total;
                progress_throttle.emit(app, progress);
            })
            .map_err(|error| error.to_string())?;
        base += length as u64;
        if use_plan_range {
            break;
        }
    }
    Ok(())
}

/* A standalone blank check inspects exactly the requested range instead of
 * the block-aligned erase range used after an erase stage. */
fn blank_check_exact(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    segments: &[DataSegment],
    raw: bool,
) -> Result<(), String> {
    let total: u64 = segments.iter().map(|segment| segment.length as u64).sum();
    let mut base = 0u64;
    let mut progress_throttle = ProgressThrottle::default();
    for segment in segments {
        programmer
            .blank_check(
                segment.physical_address,
                segment.length,
                raw,
                |mut progress| {
                    progress.completed += base;
                    progress.total = total;
                    progress_throttle.emit(app, progress);
                },
            )
            .map_err(|error| error.to_string())?;
        base += segment.length as u64;
    }
    Ok(())
}

fn transfer_read(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    segments: &[DataSegment],
    raw: bool,
    output: &mut File,
    total: u64,
) -> Result<(), String> {
    let mut base = 0u64;
    let mut progress_throttle = ProgressThrottle::default();
    for segment in segments {
        programmer
            .read_to_writer(
                segment.physical_address,
                segment.length,
                raw,
                output,
                |mut progress| {
                    progress.completed += base;
                    progress.total = total;
                    progress_throttle.emit(app, progress);
                },
            )
            .map_err(|error| error.to_string())?;
        base += segment.length as u64;
    }
    Ok(())
}

fn transfer_program(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    request: &PipelineRequest,
    segments: &[DataSegment],
    total: u64,
) -> Result<(), String> {
    let path = request
        .input_path
        .as_ref()
        .ok_or("input image is required")?;
    let mut input = File::open(path).map_err(|error| error.to_string())?;
    let mut base = 0u64;
    let mut progress_throttle = ProgressThrottle::default();
    for segment in segments {
        input
            .seek(SeekFrom::Start(
                request.input_offset + segment.logical_offset,
            ))
            .map_err(|error| error.to_string())?;
        programmer
            .program_reader(
                segment.physical_address,
                &mut input,
                segment.length as u64,
                request.options.raw,
                request.options.erase_before_program && request.options.skip_blank_pages,
                |mut progress| {
                    progress.completed += base;
                    progress.total = total;
                    progress_throttle.emit(app, progress);
                },
            )
            .map_err(|error| error.to_string())?;
        base += segment.length as u64;
    }
    Ok(())
}

fn transfer_verify(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    request: &PipelineRequest,
    segments: &[DataSegment],
    total: u64,
) -> Result<(), String> {
    let path = request
        .input_path
        .as_ref()
        .ok_or("input image is required")?;
    let mut input = File::open(path).map_err(|error| error.to_string())?;
    let mut base = 0u64;
    let mut progress_throttle = ProgressThrottle::default();
    for segment in segments {
        input
            .seek(SeekFrom::Start(
                request.input_offset + segment.logical_offset,
            ))
            .map_err(|error| error.to_string())?;
        programmer
            .verify_reader(
                segment.physical_address,
                &mut input,
                segment.length as u64,
                request.options.raw,
                |mut progress| {
                    progress.completed += base;
                    progress.total = total;
                    progress_throttle.emit(app, progress);
                },
            )
            .map_err(|error| error.to_string())?;
        base += segment.length as u64;
    }
    Ok(())
}

fn emit_manual_progress(
    app: &AppHandle,
    operation: &str,
    completed: u64,
    total: u64,
    message: &str,
) {
    let _ = app.emit(
        "operation-progress",
        OperationProgress {
            operation: operation.into(),
            completed,
            total,
            bytes_per_second: 0,
            message: message.into(),
        },
    );
}

fn input_size(request: &PipelineRequest) -> Result<Option<u64>, String> {
    request
        .input_path
        .as_ref()
        .map(|path| {
            std::fs::metadata(path)
                .map(|metadata| metadata.len())
                .map_err(|error| error.to_string())
        })
        .transpose()
}

fn format_id(id: &[u8]) -> String {
    id.iter()
        .map(|value| format!("{value:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn crc32_stream(reader: &mut impl Read) -> Result<u32, String> {
    let mut hasher = crc32fast::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher.finalize())
}

fn success_message(operation: PipelineOperation) -> &'static str {
    match operation {
        PipelineOperation::Read => "Flash image was read successfully",
        PipelineOperation::Program => {
            "Image was programmed successfully and all requested checks passed"
        }
        PipelineOperation::Verify => "Flash contents match the selected image",
        PipelineOperation::Erase => "Selected flash range was erased and checked",
        PipelineOperation::BlankCheck => "Selected flash range is blank",
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DetectRequest {
    voltage_mv: u32,
    #[serde(default)]
    kind: Option<FlashKind>,
    #[serde(default = "default_id_length")]
    id_length: u8,
    #[serde(default = "default_true")]
    internal_ecc: bool,
    #[serde(default = "default_detect_frequency")]
    maximum_clock_khz: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DetectOutcome {
    voltage_mv: u32,
    measured_voltage_mv: u32,
    id: String,
    probe_mode: String,
    matched: Option<String>,
    programmable: bool,
    confirmed: bool,
    candidates: Vec<ChipSummary>,
}

fn default_id_length() -> u8 {
    16
}

fn default_detect_frequency() -> u32 {
    18_000
}

/* Identification at one explicitly chosen VIO.  The other voltage is never
 * tried automatically because an incorrect VIO can damage the target. */
#[tauri::command]
async fn detect_chip(
    request: DetectRequest,
    state: State<'_, BackendState>,
) -> Result<DetectOutcome, String> {
    if request.voltage_mv != 1800 && request.voltage_mv != 3300 {
        return Err("probe voltage must be 1.8 V or 3.3 V".into());
    }
    if !(1..=16).contains(&request.id_length) {
        return Err("ID length must be between 1 and 16 bytes".into());
    }
    if request.maximum_clock_khz == 0 {
        return Err("probe frequency must be greater than 0".into());
    }
    /* Probe + confirm configure can take seconds with stability reads. */
    let database = state.database.clone();
    let programmer = state.programmer.clone();
    tauri::async_runtime::spawn_blocking(move || {
        detect_chip_blocking(request, database, programmer)
    })
    .await
    .map_err(|error| format!("detect worker failed: {error}"))?
}

fn detect_chip_blocking(
    request: DetectRequest,
    database: ChipDatabase,
    programmer: Arc<Mutex<ProgrammerClient>>,
) -> Result<DetectOutcome, String> {
    let mut programmer = programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    if !programmer.snapshot.connected {
        programmer.connect().map_err(|error| error.to_string())?;
    }
    programmer.clear_abort();
    if !programmer.specified_voltage_probe_supported() {
        return Err("connected firmware cannot probe at a specified voltage".into());
    }

    /* Reserve one byte for controllers that expose an idle byte before the
     * first JEDEC byte; the protocol caps a probe at 16 bytes. */
    let probe_length = request.id_length.saturating_add(1).min(16) as u32;
    let mut id = Vec::new();
    let mut probe_mode = 0u8;
    let mut candidates: Vec<&ChipDefinition> = Vec::new();
    for mode in 0u8..=2u8 {
        let raw_probe_id = programmer
            .auto_probe_id(request.voltage_mv, probe_length, mode)
            .map_err(|error| error.to_string())?;
        let probe_id = normalize_probe_id(&raw_probe_id);
        if mode == 0 {
            id = probe_id.clone();
        }
        let mut current: Vec<&ChipDefinition> = database
            .all()
            .iter()
            .filter(|chip| chip.voltage_mv == request.voltage_mv)
            .filter(|chip| request.kind.is_none_or(|kind| chip.kind == kind))
            .filter(|chip| match mode {
                1 => chip.id_method == "opcode_addr",
                2 => chip.id_method == "opcode_dummy",
                _ => chip.id_method == "opcode",
            })
            .filter(|chip| chip.id.len() >= 2 && probe_id.starts_with(&chip.id))
            .collect();
        current.sort_by_key(|chip| std::cmp::Reverse(chip.id.len()));
        if !current.is_empty() {
            id = probe_id;
            probe_mode = mode;
            candidates = current;
            break;
        }
    }

    let snapshot = programmer
        .refresh_target_state()
        .map_err(|error| error.to_string())?;
    let matched = candidates.first().copied();
    let mut confirmed = false;
    if let Some(chip) = matched.filter(|chip| chip.programmable) {
        /* Confirm with ID-only stability.  A full page READ here used to fail
         * with status 10 on NAND whose first page has uncorrectable ECC, even
         * though JEDEC matching already succeeded. */
        programmer
            .configure_chip_with_ecc(
                chip,
                true,
                request.maximum_clock_khz,
                1,
                3,
                request.internal_ecc,
                false,
            )
            .map_err(|error| format!("confirm detected target {}: {error}", chip.name))?;
        confirmed = true;
    }
    Ok(DetectOutcome {
        voltage_mv: request.voltage_mv,
        measured_voltage_mv: snapshot.measured_voltage_mv,
        id: format_id(&id),
        probe_mode: probe_mode_name(probe_mode).into(),
        matched: matched.map(|chip| chip.name.clone()),
        programmable: matched.is_some_and(|chip| chip.programmable),
        confirmed,
        candidates: candidates.iter().map(|chip| ChipSummary::from(*chip)).collect(),
    })
}

/* Some QSPI controllers emit idle bytes before the JEDEC response.  JEDEC
 * manufacturer IDs never use 00 or FF, so only leading padding is dropped;
 * an all-idle response stays intact so a missing target reads as unknown. */
fn normalize_probe_id(id: &[u8]) -> Vec<u8> {
    match id.iter().position(|value| *value != 0xFF && *value != 0x00) {
        Some(first) => id[first..].to_vec(),
        None => id.to_vec(),
    }
}

fn probe_mode_name(mode: u8) -> &'static str {
    match mode {
        1 => "opcode + address",
        2 => "opcode + dummy",
        _ => "standard opcode",
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiagnoseRequest {
    model: String,
    length: u32,
    #[serde(default = "default_diagnose_reads")]
    reads: u32,
    #[serde(default = "default_true")]
    adaptive: bool,
    #[serde(default = "default_frequency")]
    maximum_clock_khz: u32,
    #[serde(default = "default_bus_width")]
    preferred_width: u8,
    #[serde(default = "default_stability_reads")]
    stability_reads: u8,
    #[serde(default = "default_true")]
    internal_ecc: bool,
}

fn default_diagnose_reads() -> u32 {
    5
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnoseOutcome {
    model: String,
    id: String,
    passes: u32,
    bytes_per_pass: u32,
    crc32: String,
    seconds: f64,
    mib_per_second: f64,
    clock_khz: u32,
}

#[tauri::command]
async fn diagnose_target(
    request: DiagnoseRequest,
    app: AppHandle,
    state: State<'_, BackendState>,
) -> Result<DiagnoseOutcome, String> {
    /* A 1000-pass bulk-read diagnose can run for minutes; keep it off the
     * async/UI worker and report pass-level progress only. */
    if request.length == 0 {
        return Err("diagnose length must be greater than zero".into());
    }
    if request.reads == 0 || request.reads > 10_000 {
        return Err("diagnose passes must be between 1 and 10000".into());
    }
    let chip = state
        .database
        .by_name(&request.model)
        .ok_or_else(|| format!("SPI chip {} is not in the database", request.model))?
        .clone();
    let programmer = state.programmer.clone();
    let abort_requested = state.abort_requested.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        diagnose_target_blocking(request, app_handle, programmer, abort_requested, chip)
    })
    .await
    .map_err(|error| format!("diagnose worker failed: {error}"))?
}

fn diagnose_target_blocking(
    request: DiagnoseRequest,
    app: AppHandle,
    programmer: Arc<Mutex<ProgrammerClient>>,
    abort_requested: Arc<AtomicBool>,
    chip: ChipDefinition,
) -> Result<DiagnoseOutcome, String> {
    let length = request.length.min(chip.total_size.min(u32::MAX as u64) as u32);
    let passes = request.reads.max(1);
    abort_requested.store(false, Ordering::SeqCst);
    let mut programmer = programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer.clear_abort();
    let id = programmer
        .configure_chip_with_ecc(
            &chip,
            request.adaptive,
            request.maximum_clock_khz,
            request.preferred_width,
            request.stability_reads,
            request.internal_ecc,
            true,
        )
        .map_err(|error| error.to_string())?;

    let started = Instant::now();
    let mut reference = Vec::new();
    let mut progress_throttle = ProgressThrottle::default();
    for attempt in 0..passes {
        progress_throttle.emit(
            &app,
            OperationProgress {
                operation: format!("Diagnose {}/{}", attempt + 1, passes),
                completed: attempt as u64,
                total: passes as u64,
                bytes_per_second: 0,
                message: format!("Diagnose {}/{}", attempt + 1, passes),
            },
        );
        /* Skip per-chunk read progress — 1000 short passes would flood the UI. */
        let data = programmer
            .read(0, length, false, |_| {})
            .map_err(|error| error.to_string())?;
        if attempt == 0 {
            reference = data;
        } else if data != reference {
            return Err(format!(
                "bulk-read stability check failed on pass {}",
                attempt + 1
            ));
        }
    }
    progress_throttle.emit(
        &app,
        OperationProgress {
            operation: format!("Diagnose {passes}/{passes}"),
            completed: passes as u64,
            total: passes as u64,
            bytes_per_second: 0,
            message: format!("Diagnose {passes}/{passes}"),
        },
    );
    let elapsed = started.elapsed().as_secs_f64();
    let bytes = length as f64 * passes as f64;
    Ok(DiagnoseOutcome {
        model: chip.name.clone(),
        id: format_id(&id),
        passes,
        bytes_per_pass: length,
        crc32: format!("{:08X}", qkflash_core::protocol::crc32(&reference)),
        seconds: elapsed,
        mib_per_second: if elapsed > 0.0 {
            bytes / elapsed / (1024.0 * 1024.0)
        } else {
            0.0
        },
        clock_khz: programmer.snapshot.current_clock_khz,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BenchmarkRequest {
    #[serde(default = "default_direction")]
    direction: String,
    total: u32,
    #[serde(default = "default_true")]
    verify: bool,
}

fn default_direction() -> String {
    "both".into()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchmarkLeg {
    direction: String,
    bytes: u32,
    seconds: f64,
    mib_per_second: f64,
}

#[tauri::command]
async fn run_usb_benchmark(
    request: BenchmarkRequest,
    app: AppHandle,
    state: State<'_, BackendState>,
) -> Result<Vec<BenchmarkLeg>, String> {
    /* A 128 MiB bidirectional run takes several seconds; keep it off the
     * async/UI worker the same way Auto/program pipelines do. */
    if request.total == 0 {
        return Err("benchmark size must be greater than zero".into());
    }
    if !matches!(request.direction.as_str(), "in" | "out" | "both") {
        return Err("direction must be in, out or both".into());
    }
    let programmer = state.programmer.clone();
    let abort_requested = state.abort_requested.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        run_usb_benchmark_blocking(request, app_handle, programmer, abort_requested)
    })
    .await
    .map_err(|error| format!("benchmark worker failed: {error}"))?
}

fn run_usb_benchmark_blocking(
    request: BenchmarkRequest,
    app: AppHandle,
    programmer: Arc<Mutex<ProgrammerClient>>,
    abort_requested: Arc<AtomicBool>,
) -> Result<Vec<BenchmarkLeg>, String> {
    abort_requested.store(false, Ordering::SeqCst);
    let mut programmer = programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer.clear_abort();
    if !programmer.usb_benchmark_supported() {
        return Err("connected firmware does not advertise the USB benchmark".into());
    }
    let mut legs = Vec::new();
    let mut progress_throttle = ProgressThrottle::default();
    for (label, upload) in [("in", false), ("out", true)] {
        if request.direction != "both" && request.direction != label {
            continue;
        }
        let elapsed = programmer
            .usb_benchmark(upload, request.total, request.verify, |mut progress| {
                progress.operation = format!("USB {label}");
                progress_throttle.emit(&app, progress);
            })
            .map_err(|error| error.to_string())?;
        let seconds = elapsed.as_secs_f64();
        legs.push(BenchmarkLeg {
            direction: label.into(),
            bytes: request.total,
            seconds,
            mib_per_second: if seconds > 0.0 {
                request.total as f64 / seconds / (1024.0 * 1024.0)
            } else {
                0.0
            },
        });
    }
    Ok(legs)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectRunResult {
    status: String,
    duration_ms: u64,
    bytes_processed: u64,
    detected_id: String,
    bad_blocks: Vec<u32>,
    stages: Vec<PipelineStageResult>,
    message: String,
    error: Option<String>,
}

/* Runs every enabled input of a recipe in one session, mirroring the CLI
 * project-run command.  A single preflight and bad-block scan are shared by
 * all inputs; each input then follows the recipe action order. */
#[tauri::command]
async fn run_project(
    recipe: ProjectRecipe,
    app: AppHandle,
    state: State<'_, BackendState>,
) -> Result<ProjectRunResult, String> {
    recipe
        .validate(&state.database)
        .map_err(|error| error.to_string())?;
    let chip = state
        .database
        .by_name(&recipe.chip.model)
        .ok_or_else(|| format!("SPI chip {} is not in the database", recipe.chip.model))?
        .clone();
    if !chip.programmable {
        return Err(format!(
            "{} is identification-only: {}",
            chip.name, chip.support_reason
        ));
    }
    let programmer = state.programmer.clone();
    let abort_requested = state.abort_requested.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        run_project_blocking(recipe, app_handle, programmer, abort_requested, chip)
    })
    .await
    .map_err(|error| format!("project worker failed: {error}"))?
}

fn run_project_blocking(
    recipe: ProjectRecipe,
    app: AppHandle,
    programmer: Arc<Mutex<ProgrammerClient>>,
    abort_requested: Arc<AtomicBool>,
    chip: ChipDefinition,
) -> Result<ProjectRunResult, String> {
    let raw = recipe.nand.data_layout == "main+oob";
    let policy = match recipe.nand.bad_block_policy.as_str() {
        "stop" => "stop",
        "skip" | "skip-globally" | "partition-skip" => "skip-globally",
        other => return Err(format!("bad-block policy {other} is not supported")),
    };
    let erase_chip = recipe.actions.iter().any(|action| action == "erase-chip");
    let erase_segments = !erase_chip
        && recipe
            .actions
            .iter()
            .any(|action| action == "erase" || action == "erase-if-required");
    let blank = recipe.actions.iter().any(|action| action == "blank-check");
    let program = recipe.actions.iter().any(|action| action == "program");
    let verify = recipe.actions.iter().any(|action| action == "verify");

    let mut stages = vec![PipelineStageResult {
        id: "preflight".into(),
        label: "Preflight safety checks".into(),
        state: "pending".into(),
        duration_ms: 0,
        message: String::new(),
    }];
    if chip.kind == FlashKind::Nand {
        stages.push(PipelineStageResult {
            id: "bad-block-scan".into(),
            label: "Scan NAND bad blocks".into(),
            state: "pending".into(),
            duration_ms: 0,
            message: String::new(),
        });
    }
    if erase_chip {
        stages.push(PipelineStageResult {
            id: "erase-chip".into(),
            label: "Erase entire chip".into(),
            state: "pending".into(),
            duration_ms: 0,
            message: String::new(),
        });
    }
    if blank && erase_chip {
        stages.push(PipelineStageResult {
            id: "blank-check-chip".into(),
            label: "Blank-check entire chip".into(),
            state: "pending".into(),
            duration_ms: 0,
            message: String::new(),
        });
    }
    /* Program every image first, then verify them all — matches Auto-style
     * "write then check" rather than write/verify per file. */
    for (index, input) in recipe.inputs.iter().enumerate() {
        let name = input
            .file
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("image")
            .to_string();
        for (id, label, enabled) in [
            ("erase", "Erase", erase_segments),
            ("blank-check", "Blank-check", blank && !erase_chip),
            ("program", "Program", program),
        ] {
            if enabled {
                stages.push(PipelineStageResult {
                    id: format!("{id}#{index}"),
                    label: format!("{label} {name}"),
                    state: "pending".into(),
                    duration_ms: 0,
                    message: String::new(),
                });
            }
        }
    }
    if verify {
        for (index, input) in recipe.inputs.iter().enumerate() {
            let name = input
                .file
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("image")
                .to_string();
            stages.push(PipelineStageResult {
                id: format!("verify#{index}"),
                label: format!("Verify {name}"),
                state: "pending".into(),
                duration_ms: 0,
                message: String::new(),
            });
        }
    }

    abort_requested.store(false, Ordering::SeqCst);
    let started = Instant::now();
    let mut programmer = programmer
        .lock()
        .map_err(|_| "programmer state is poisoned")?;
    programmer.clear_abort();
    let outcome = execute_project(
        &mut programmer,
        &app,
        &recipe,
        &chip,
        raw,
        policy,
        (erase_chip, erase_segments, blank, program, verify),
        &mut stages,
    );

    let error = outcome.as_ref().err().cloned();
    if error.is_some() {
        for stage in &mut stages {
            if stage.state == "pending" {
                stage.state = "skipped".into();
                stage.message = "Not run because an earlier stage did not complete".into();
            }
        }
    }
    let cancelled = abort_requested.load(Ordering::SeqCst)
        || error.as_ref().is_some_and(|value| value.contains("cancelled"));
    let (detected_id, bytes_processed) = outcome.clone().unwrap_or_default();
    Ok(ProjectRunResult {
        status: if error.is_none() {
            "success"
        } else if cancelled {
            "cancelled"
        } else {
            "failed"
        }
        .into(),
        duration_ms: started.elapsed().as_millis() as u64,
        bytes_processed,
        detected_id,
        bad_blocks: programmer.snapshot.bad_blocks.clone(),
        stages,
        message: error
            .clone()
            .unwrap_or_else(|| "Project completed successfully".into()),
        error,
    })
}

type ProjectOutcome = Result<(String, u64), String>;

#[allow(clippy::too_many_arguments)]
fn execute_project(
    programmer: &mut ProgrammerClient,
    app: &AppHandle,
    recipe: &ProjectRecipe,
    chip: &ChipDefinition,
    raw: bool,
    policy: &str,
    actions: (bool, bool, bool, bool, bool),
    stages: &mut [PipelineStageResult],
) -> ProjectOutcome {
    let (erase_chip, erase_segments, blank, program, verify) = actions;
    let detected = execute_stage(app, stages, "preflight", || {
        if !programmer.snapshot.connected {
            return Err("programmer is not connected".into());
        }
        let id = programmer
            .configure_chip_with_ecc(
                chip,
                recipe.bus.adaptive,
                recipe.bus.max_frequency_khz,
                recipe.bus.preferred_width,
                recipe.bus.stability_reads,
                recipe.nand.internal_ecc,
                true,
            )
            .map_err(|error| error.to_string())?;
        programmer
            .refresh_target_state()
            .map_err(|error| error.to_string())?;
        if recipe.chip.require_id_match && !id.starts_with(&chip.id) {
            return Err(format!(
                "chip ID mismatch: expected {}, got {}",
                chip.jedec_hex(),
                format_id(&id)
            ));
        }
        if program
            && (erase_chip || erase_segments)
            && recipe.nand.skip_blank_pages
            && !programmer.flash_skip_blank_pages_supported()
        {
            return Err("connected firmware does not advertise all-FF page skipping".into());
        }
        Ok(format_id(&id))
    })?;

    let bad_blocks = if chip.kind == FlashKind::Nand {
        execute_stage(app, stages, "bad-block-scan", || {
            programmer
                .scan_bad_blocks()
                .map_err(|error| error.to_string())
        })?
    } else {
        vec![]
    };

    if erase_chip {
        let total = chip.total_size.min(u32::MAX as u64) as u32;
        execute_stage(app, stages, "erase-chip", || {
            let mut progress_throttle = ProgressThrottle::default();
            programmer
                .erase_with_progress(0, total, |progress| {
                    progress_throttle.emit(app, progress);
                })
                .map_err(|error| error.to_string())
        })?;
    }
    if blank && erase_chip {
        let total = chip.total_size.min(u32::MAX as u64) as u32;
        execute_stage(app, stages, "blank-check-chip", || {
            let mut progress_throttle = ProgressThrottle::default();
            programmer
                .blank_check(0, total, raw, |progress| {
                    progress_throttle.emit(app, progress);
                })
                .map_err(|error| error.to_string())
        })?;
    }

    let block_size = chip.block_size.max(1) as u64;
    struct PlannedInput {
        index: usize,
        file: PathBuf,
        file_offset: u64,
        length: u64,
        segments: Vec<DataSegment>,
    }
    let mut planned = Vec::with_capacity(recipe.inputs.len());
    for (index, input) in recipe.inputs.iter().enumerate() {
        let size = std::fs::metadata(&input.file)
            .map_err(|error| format!("{}: {error}", input.file.display()))?
            .len();
        if input.file_offset > size {
            return Err(format!("{}: file offset exceeds the image", input.file.display()));
        }
        let available = size - input.file_offset;
        let length = if input.length == 0 {
            available
        } else {
            input.length
        };
        if length == 0 || length > available {
            return Err(format!("{}: selected range exceeds the image", input.file.display()));
        }
        let partition_last_block = if recipe.nand.bad_block_policy == "partition-skip" {
            let end = input.flash_offset + length;
            Some(
                recipe
                    .nand
                    .partitions
                    .iter()
                    .find(|partition| {
                        let start = partition.start_block as u64 * block_size;
                        let partition_end = (partition.last_block as u64 + 1) * block_size;
                        input.flash_offset >= start && end <= partition_end
                    })
                    .ok_or("a project input is not contained by a NAND partition")?
                    .last_block as u64,
            )
        } else {
            None
        };
        let segments = map_segments(
            chip,
            input.flash_offset,
            length,
            &bad_blocks,
            policy,
            partition_last_block,
        )?;
        planned.push(PlannedInput {
            index,
            file: input.file.clone(),
            file_offset: input.file_offset,
            length,
            segments,
        });
    }

    let mut processed = 0u64;
    for item in &planned {
        if erase_segments {
            execute_stage(app, stages, &format!("erase#{}", item.index), || {
                for segment in &item.segments {
                    let start = segment.physical_address as u64 / block_size * block_size;
                    let end = (segment.physical_address as u64 + segment.length as u64)
                        .div_ceil(block_size)
                        * block_size;
                    programmer
                        .erase(start as u32, (end - start) as u32)
                        .map_err(|error| error.to_string())?;
                }
                Ok(())
            })?;
        }
        if blank && !erase_chip {
            execute_stage(app, stages, &format!("blank-check#{}", item.index), || {
                blank_check_exact(programmer, app, &item.segments, raw)
            })?;
        }
        if program {
            execute_stage(app, stages, &format!("program#{}", item.index), || {
                let mut file = File::open(&item.file).map_err(|error| error.to_string())?;
                let mut base = 0u64;
                let mut progress_throttle = ProgressThrottle::default();
                for segment in &item.segments {
                    file.seek(SeekFrom::Start(item.file_offset + segment.logical_offset))
                        .map_err(|error| error.to_string())?;
                    programmer
                        .program_reader(
                            segment.physical_address,
                            &mut file,
                            segment.length as u64,
                            raw,
                            (erase_chip || erase_segments) && recipe.nand.skip_blank_pages,
                            |mut progress| {
                                progress.completed += base;
                                progress.total = item.length;
                                progress_throttle.emit(app, progress);
                            },
                        )
                        .map_err(|error| error.to_string())?;
                    base += segment.length as u64;
                }
                Ok(())
            })?;
            processed += item.length;
        }
    }

    if verify {
        for item in &planned {
            execute_stage(app, stages, &format!("verify#{}", item.index), || {
                let mut file = File::open(&item.file).map_err(|error| error.to_string())?;
                let mut base = 0u64;
                let mut progress_throttle = ProgressThrottle::default();
                for segment in &item.segments {
                    file.seek(SeekFrom::Start(item.file_offset + segment.logical_offset))
                        .map_err(|error| error.to_string())?;
                    programmer
                        .verify_reader(
                            segment.physical_address,
                            &mut file,
                            segment.length as u64,
                            raw,
                            |mut progress| {
                                progress.completed += base;
                                progress.total = item.length;
                                progress_throttle.emit(app, progress);
                            },
                        )
                        .map_err(|error| error.to_string())?;
                    base += segment.length as u64;
                }
                Ok(())
            })?;
        }
    }
    Ok((detected, processed))
}

#[tauri::command]
fn abort_operation(state: State<'_, BackendState>) -> Result<(), String> {
    state.abort_requested.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
fn load_project(path: PathBuf, state: State<'_, BackendState>) -> Result<ProjectRecipe, String> {
    let recipe = ProjectRecipe::load(&path).map_err(|error| error.to_string())?;
    recipe
        .validate(&state.database)
        .map_err(|error| error.to_string())?;
    Ok(recipe)
}

#[tauri::command]
fn save_project(
    path: PathBuf,
    recipe: ProjectRecipe,
    state: State<'_, BackendState>,
) -> Result<ValidationReport, String> {
    let report = recipe
        .validate(&state.database)
        .map_err(|error| error.to_string())?;
    recipe.save(&path).map_err(|error| error.to_string())?;
    Ok(report)
}

#[tauri::command]
fn validate_project(
    recipe: ProjectRecipe,
    state: State<'_, BackendState>,
) -> Result<ValidationReport, String> {
    recipe
        .validate(&state.database)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn save_operation_report(path: PathBuf, state: State<'_, BackendState>) -> Result<(), String> {
    let report = state
        .last_report
        .lock()
        .map_err(|_| "report state is poisoned")?
        .clone()
        .ok_or("no operation result is available")?;
    std::fs::write(
        path,
        serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FirmwareUpdateRequest {
    image_path: PathBuf,
    version: u32,
}

#[tauri::command]
async fn update_firmware(
    request: FirmwareUpdateRequest,
    app: AppHandle,
    state: State<'_, BackendState>,
) -> Result<DeviceSnapshot, String> {
    /* Factory-image flash + reboot can take tens of seconds. */
    let programmer = state.programmer.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let image = std::fs::read(request.image_path).map_err(|error| error.to_string())?;
        let mut programmer = programmer
            .lock()
            .map_err(|_| "programmer state is poisoned")?;
        programmer.clear_abort();
        let mut progress_throttle = ProgressThrottle::default();
        programmer
            .firmware_update(&image, None, request.version, |progress| {
                progress_throttle.emit(&app_handle, progress);
            })
            .map_err(|error| error.to_string())?;
        /* Wait for USB re-enumeration after the MCU reset. */
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(250));
            if let Ok(snapshot) = programmer.connect() {
                return Ok(snapshot);
            }
        }
        Ok(programmer.snapshot.clone())
    })
    .await
    .map_err(|error| format!("firmware-update worker failed: {error}"))?
}

#[tauri::command]
fn close_application(app: AppHandle) {
    /* destroy() skips another closeRequested round-trip. */
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.destroy();
    } else {
        app.exit(0);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let backend = BackendState::new().expect("failed to initialize SPI flash database");
    let programmer_for_hotplug = backend.programmer.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(backend)
        .setup(move |app| {
            let handle = app.handle().clone();
            let programmer = programmer_for_hotplug;
            spawn_presence_watcher(move |event| match event {
                PresenceEvent::Removed => {
                    if let Ok(mut client) = programmer.lock() {
                        if client.snapshot.connected {
                            client.force_disconnect();
                        }
                    }
                    let _ = handle.emit(
                        "programmer-presence",
                        ProgrammerPresence { present: false },
                    );
                }
                PresenceEvent::Arrived => {
                    /* Give the WinUSB stack a moment to finish enumerating. */
                    let handle = handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(350));
                        let _ = handle.emit(
                            "programmer-presence",
                            ProgrammerPresence { present: true },
                        );
                    });
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_snapshot,
            list_chips,
            connect_programmer,
            disconnect_programmer,
            ping_programmer,
            programmer_is_present,
            release_flash,
            configure_chip,
            probe_id,
            detect_chip,
            scan_bad_blocks,
            diagnose_target,
            run_usb_benchmark,
            run_project,
            inspect_image,
            copy_file,
            create_fill_image,
            read_file_range,
            write_file_range,
            fill_file_range,
            find_in_file,
            read_memory,
            plan_operation,
            execute_pipeline,
            abort_operation,
            load_project,
            save_project,
            validate_project,
            save_operation_report,
            update_firmware,
            close_application,
        ])
        .run(tauri::generate_context!())
        .expect("error while running QKFlash");
}

#[cfg(test)]
mod tests {
    use super::*;
    use qkflash_core::PipelineOptions;
    use std::io::Cursor;

    #[test]
    fn streaming_crc_matches_protocol_reference() {
        assert_eq!(
            crc32_stream(&mut Cursor::new(b"123456789")).unwrap(),
            0xcbf4_3926
        );
    }

    #[test]
    fn global_skip_maps_logical_data_around_bad_blocks() {
        let database = ChipDatabase::embedded().unwrap();
        let chip = database.by_name("W25N01GV").unwrap();
        let options = PipelineOptions {
            bad_block_policy: "skip-globally".into(),
            ..Default::default()
        };
        let request = PipelineRequest {
            operation: PipelineOperation::Program,
            chip_model: chip.name.clone(),
            address: 0,
            length: chip.block_size as u64 * 2,
            input_path: Some("image.bin".into()),
            input_offset: 0,
            output_path: None,
            partitions: vec![],
            options,
        };
        let plan = build_operation_plan(&request, chip, Some(request.length)).unwrap();
        let segments = build_data_segments(&request, chip, &plan, &[0]).unwrap();
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].physical_address, chip.block_size);
        assert_eq!(segments[1].physical_address, chip.block_size * 2);
        assert_eq!(segments[1].logical_offset, chip.block_size as u64);
    }
}

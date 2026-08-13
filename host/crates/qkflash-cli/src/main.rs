use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use qkflash_core::{
    ChipDatabase, ChipDefinition, DeviceSnapshot, FlashKind, OperationProgress, ProgrammerClient,
    ProjectRecipe, ProtocolError, default_transport,
};
use serde::Serialize;
use serde_json::json;
use std::{
    fs::{File, OpenOptions},
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static VERBOSE: AtomicBool = AtomicBool::new(false);
static CANCEL_FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static CTRL_C_INSTALLED: OnceLock<()> = OnceLock::new();

#[derive(Parser)]
#[command(
    name = "qkflash",
    version,
    about = "QKFlash SPI NOR/NAND programmer CLI"
)]
struct Cli {
    /// Emit one machine-readable JSON document on stdout.
    #[arg(long, global = true)]
    json: bool,
    /// Print connection and cleanup diagnostics on stderr.
    #[arg(short, long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List chip definitions in the embedded database.
    ListChips {
        #[arg(long, value_enum)]
        kind: Option<KindArg>,
        /// Include identification-only entries.
        #[arg(long)]
        all: bool,
    },
    /// Show one chip definition.
    ChipInfo { model: String },
    /// Connect to the programmer and report firmware capabilities.
    Probe,
    /// Probe one explicitly selected target voltage and match its JEDEC ID.
    /// The command never tries the other voltage automatically.
    Detect {
        #[arg(long, value_enum)]
        voltage: VoltageArg,
        #[arg(long, value_enum)]
        kind: Option<KindArg>,
        #[arg(long, default_value_t = 16)]
        id_length: u32,
        /// NAND internal ECC policy used when confirming a programmable match.
        #[arg(long, value_enum, default_value_t = EccPolicy::On)]
        ecc: EccPolicy,
    },
    /// Configure a target and read its JEDEC ID.
    ReadId(TargetArgs),
    /// Configure a NAND target and list bad blocks.
    ScanBadBlocks(TargetArgs),
    /// Repeatedly read one range and verify stable data.
    Diagnose {
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long, default_value = "64KiB", value_parser = parse_size)]
        length: u64,
        #[arg(long, default_value_t = 5)]
        reads: u8,
    },
    /// Read flash contents to a file.
    Read {
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        offset: u64,
        #[arg(long, value_parser = parse_size)]
        length: Option<u64>,
        #[arg(long)]
        raw: bool,
        #[arg(long)]
        force: bool,
    },
    /// Erase a range and optionally blank-check it.
    Erase {
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        offset: u64,
        #[arg(long, value_parser = parse_size)]
        length: Option<u64>,
        #[arg(long)]
        no_blank_check: bool,
        #[arg(long, value_enum, default_value_t = BadBlockPolicy::Stop)]
        bad_block_policy: BadBlockPolicy,
    },
    /// Erase, program and verify an image. All-FF NAND pages are skipped by default.
    #[command(alias = "write")]
    Program {
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long)]
        input: PathBuf,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        offset: u64,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        input_offset: u64,
        #[arg(long, value_parser = parse_size)]
        length: Option<u64>,
        #[arg(long)]
        raw: bool,
        #[arg(long)]
        no_erase: bool,
        #[arg(long)]
        no_blank_check: bool,
        #[arg(long)]
        no_verify: bool,
        /// Program erased all-FF pages instead of using the device skip capability.
        #[arg(long)]
        no_skip_blank_pages: bool,
        #[arg(long, value_enum, default_value_t = BadBlockPolicy::Stop)]
        bad_block_policy: BadBlockPolicy,
    },
    /// Compare flash contents with an image.
    Verify {
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long)]
        input: PathBuf,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        offset: u64,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        input_offset: u64,
        #[arg(long, value_parser = parse_size)]
        length: Option<u64>,
        #[arg(long)]
        raw: bool,
        #[arg(long, value_enum, default_value_t = BadBlockPolicy::Stop)]
        bad_block_policy: BadBlockPolicy,
    },
    /// Check that a flash range contains only 0xFF.
    BlankCheck {
        #[command(flatten)]
        target: TargetArgs,
        #[arg(long, default_value = "0", value_parser = parse_size)]
        offset: u64,
        #[arg(long, value_parser = parse_size)]
        length: Option<u64>,
        #[arg(long)]
        raw: bool,
    },
    /// Measure USB protocol payload throughput.
    UsbBenchmark {
        #[arg(long, value_enum, default_value_t = UsbDirection::Both)]
        direction: UsbDirection,
        #[arg(long, default_value = "64MiB", value_parser = parse_size)]
        total: u64,
        /// Check the benchmark pattern on the device (OUT) or host (IN). Off by
        /// default so a bare run measures the USB transport ceiling; pattern
        /// checking holds OUT about 4 MiB/s below the raw pipe rate.
        #[arg(long)]
        verify: bool,
    },
    /// Inspect and validate a project recipe.
    ProjectValidate {
        #[arg(long)]
        project: PathBuf,
    },
    /// Run every input/action in a project recipe.
    ProjectRun {
        #[arg(long)]
        project: PathBuf,
    },
    /// Update the programmer from one factory image; A/B is selected automatically.
    FirmwareUpdate {
        #[arg(long)]
        input: PathBuf,
        #[arg(long, default_value_t = 0)]
        version: u32,
    },
}

#[derive(Args, Clone)]
struct TargetArgs {
    #[arg(long)]
    chip: String,
    #[arg(long, default_value = "72MHz", value_parser = parse_frequency)]
    max_frequency: u32,
    #[arg(long, default_value_t = 4, value_parser = parse_bus_width)]
    bus_width: u8,
    #[arg(long, default_value_t = 3)]
    stability_reads: u8,
    #[arg(long)]
    no_adaptive: bool,
    /// NAND internal ECC policy. It is enabled by default.
    #[arg(long, value_enum, default_value_t = EccPolicy::On)]
    ecc: EccPolicy,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Nor,
    Nand,
}

#[derive(Clone, Copy, ValueEnum)]
enum EccPolicy {
    On,
    Off,
}

impl EccPolicy {
    fn enabled(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum VoltageArg {
    #[value(name = "1.8", alias = "1800")]
    V1v8,
    #[value(name = "3.3", alias = "3300")]
    V3v3,
}

impl VoltageArg {
    fn millivolts(self) -> u32 {
        match self {
            Self::V1v8 => 1800,
            Self::V3v3 => 3300,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
enum BadBlockPolicy {
    /// Refuse an operation whose physical range contains a bad NAND block.
    Stop,
    /// Remap logical blocks onto subsequent good physical blocks.
    SkipGlobally,
    /// Use physical addresses and do not reject marked bad blocks.
    Physical,
}

#[derive(Clone, Copy, ValueEnum)]
enum UsbDirection {
    In,
    Out,
    Both,
}

#[derive(Debug, Clone, Serialize)]
struct StageReport {
    name: String,
    seconds: f64,
    bytes: u64,
    mib_per_second: f64,
}

#[derive(Debug, Clone)]
struct Segment {
    physical_address: u32,
    logical_offset: u64,
    length: u32,
}

struct Session {
    programmer: ProgrammerClient,
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.programmer.snapshot.target_enabled {
            trace("Disabling target power");
            let _ = self.programmer.target_enable(false, 0);
        }
        trace("Releasing flash interface");
        let _ = self.programmer.release_flash();
        trace("Closing WinUSB transport");
        self.programmer.disconnect();
        trace("Disconnected");
    }
}

fn main() {
    let cli = Cli::parse();
    let json_output = cli.json;
    if let Err(error) = run(cli) {
        let cancelled = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<ProtocolError>())
            .is_some_and(|cause| cause.code() == "cancelled");
        emit_error(json_output, &error);
        std::process::exit(if cancelled { 130 } else { 1 });
    }
}

fn run(cli: Cli) -> Result<()> {
    VERBOSE.store(cli.verbose, Ordering::Relaxed);
    let database = ChipDatabase::embedded().context("load embedded SPI flash database")?;
    match cli.command {
        Command::ListChips { kind, all } => {
            let kind = kind.map(|kind| match kind {
                KindArg::Nor => FlashKind::Nor,
                KindArg::Nand => FlashKind::Nand,
            });
            let chips = database.summaries(kind, !all);
            if cli.json {
                print_json(&chips)?;
            } else {
                for chip in chips {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        chip.kind_label,
                        chip.name,
                        chip.jedec_id,
                        chip.capacity_label,
                        if chip.programmable {
                            "programmable"
                        } else {
                            "ID-only"
                        }
                    );
                }
            }
        }
        Command::ChipInfo { model } => {
            let chip = find_chip(&database, &model)?;
            if cli.json {
                print_json(&qkflash_core::ChipSummary::from(chip))?;
            } else {
                print_chip(chip);
            }
        }
        Command::Probe => {
            let mut session = connect()?;
            let snapshot = session
                .programmer
                .refresh_target_state()
                .unwrap_or_else(|_| session.programmer.snapshot.clone());
            if cli.json {
                print_json(
                    &json!({"device": snapshot, "capabilities": session.programmer.capabilities}),
                )?;
            } else {
                print_device(&snapshot, &session.programmer);
            }
        }
        Command::Detect {
            voltage,
            kind,
            id_length,
            ecc,
        } => {
            if !(1..=16).contains(&id_length) {
                bail!("--id-length must be between 1 and 16 bytes");
            }
            let expected_mv = voltage.millivolts();
            let mut session = connect()?;
            let kind = kind.map(|kind| match kind {
                KindArg::Nor => FlashKind::Nor,
                KindArg::Nand => FlashKind::Nand,
            });
            let mut id = Vec::new();
            let mut probe_mode = 0u8;
            let mut candidates: Vec<&ChipDefinition> = Vec::new();
            /* Reserve one byte for controllers that expose an idle byte
             * before the first JEDEC byte.  The protocol caps a probe at 16
             * bytes, so the default 16-byte request remains unchanged. */
            let probe_length = id_length.saturating_add(1).min(16);
            for mode in 0u8..=2u8 {
                let raw_probe_id =
                    session
                        .programmer
                        .auto_probe_id(expected_mv, probe_length, mode)?;
                /* Some QSPI controllers return one or more idle bytes (00 or
                 * FF) before the JEDEC response when the generic command is
                 * issued without a chip profile.  JEDEC manufacturer IDs do
                 * not use either value, so discard only that leading padding
                 * before matching the database.  Keep an all-idle response
                 * intact so a disconnected target is still reported unknown. */
                let probe_id = normalize_probe_id(&raw_probe_id);
                if cli.verbose {
                    eprintln!(
                        "[trace] Probe mode {} returned {}",
                        probe_mode_name(mode),
                        format_id(&probe_id)
                    );
                }
                if mode == 0 {
                    id = probe_id.clone();
                }
                let mut current: Vec<&ChipDefinition> = database
                    .all()
                    .iter()
                    .filter(|chip| chip.voltage_mv == expected_mv)
                    .filter(|chip| kind.is_none_or(|kind| chip.kind == kind))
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
            let snapshot = session.programmer.refresh_target_state()?;
            let matched = candidates.first().copied();
            if let Some(chip) = matched.filter(|chip| chip.programmable) {
                /* The generic probe is complete; now run the normal profile
                 * configuration and stability checks at the same voltage. */
                let confirm_khz =
                    if session.programmer.snapshot.firmware_version.contains("at32") {
                        18_000
                    } else {
                        1_000
                    };
                session
                    .programmer
                    .configure_chip_with_ecc(
                        chip,
                        true,
                        confirm_khz,
                        1,
                        3,
                        ecc.enabled(),
                        false,
                    )
                    .with_context(|| format!("confirm detected target {}", chip.name))?;
            }
            let candidate_summaries: Vec<_> = candidates
                .iter()
                .map(|chip| qkflash_core::ChipSummary::from(*chip))
                .collect();
            let result = json!({
                "voltage_mv": expected_mv,
                "measured_voltage_mv": snapshot.measured_voltage_mv,
                "id": format_id(&id),
                "probe_mode": probe_mode_name(probe_mode),
                "matched": matched.map(|chip| chip.name.clone()),
                "programmable": matched.map(|chip| chip.programmable).unwrap_or(false),
                "candidates": candidate_summaries,
            });
            if cli.json {
                print_json(&result)?;
            } else if let Some(chip) = matched {
                println!(
                    "Detected {} ({}) at {} mV; JEDEC ID {}",
                    chip.name,
                    chip.kind.label(),
                    expected_mv,
                    format_id(&id)
                );
                println!("Probe mode: {}", probe_mode_name(probe_mode));
                if !chip.programmable {
                    println!("Identification-only: {}", chip.support_reason);
                }
                if candidates.len() > 1 {
                    println!(
                        "{} matching database entries; selected the longest ID match",
                        candidates.len()
                    );
                }
            } else {
                println!("Unknown JEDEC ID {} at {} mV", format_id(&id), expected_mv);
                println!("Probe modes tried: standard, address, dummy");
            }
        }
        Command::ReadId(target) => {
            let (session, chip, id) = open_target(&database, &target)?;
            let result = json!({"model": chip.name, "id": format_id(&id), "device": session.programmer.snapshot});
            if cli.json {
                print_json(&result)?;
            } else {
                print_target(&session.programmer.snapshot, &chip, &id);
            }
        }
        Command::ScanBadBlocks(target) => {
            let (mut session, chip, id) = open_target(&database, &target)?;
            ensure_nand(&chip)?;
            let bad = session.programmer.scan_bad_blocks()?;
            if cli.json {
                print_json(&json!({"model": chip.name, "id": format_id(&id), "bad_blocks": bad}))?;
            } else {
                println!(
                    "{}: {} bad block(s): {}",
                    chip.name,
                    bad.len(),
                    format_blocks(&bad)
                );
            }
        }
        Command::Diagnose {
            target,
            length,
            reads,
        } => {
            let (mut session, chip, id) = open_target(&database, &target)?;
            let length = checked_range(&chip, 0, Some(length), false)?.1;
            let started = Instant::now();
            let mut reference = Vec::new();
            for attempt in 0..reads.max(1) {
                let data = session.programmer.read(0, length, false, |_| {})?;
                if attempt == 0 {
                    reference = data;
                } else if data != reference {
                    bail!("bulk-read stability check failed on pass {}", attempt + 1);
                }
            }
            let elapsed = started.elapsed();
            let bytes = length as u64 * reads.max(1) as u64;
            let result = json!({
                "model": chip.name, "id": format_id(&id), "passes": reads.max(1),
                "bytes_per_pass": length, "crc32": format!("{:08X}", qkflash_core::protocol::crc32(&reference)),
                "seconds": elapsed.as_secs_f64(), "mib_per_second": rate(bytes, elapsed),
                "clock_khz": session.programmer.snapshot.current_clock_khz,
            });
            if cli.json {
                print_json(&result)?;
            } else {
                print_target(&session.programmer.snapshot, &chip, &id);
                println!("Stable reads: {} x {} bytes", reads.max(1), length);
                println!("CRC32: {}", result["crc32"].as_str().unwrap_or(""));
                println!("Throughput: {:.3} MiB/s", rate(bytes, elapsed));
            }
        }
        Command::Read {
            target,
            output,
            offset,
            length,
            raw,
            force,
        } => {
            if output.exists() && !force {
                bail!("output exists; pass --force to replace it");
            }
            let (mut session, chip, id) = open_target(&database, &target)?;
            let (offset, length) = checked_range(&chip, offset, length, raw)?;
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&output)
                .with_context(|| format!("create {}", output.display()))?;
            let stage = timed("read", length as u64, || {
                session
                    .programmer
                    .read_to_writer(offset, length, raw, &mut file, progress())
            })?;
            file.flush()?;
            emit_result(cli.json, &chip, &id, &[stage], json!({"output": output}))?;
        }
        Command::Erase {
            target,
            offset,
            length,
            no_blank_check,
            bad_block_policy,
        } => {
            let (mut session, chip, id) = open_target(&database, &target)?;
            let (offset, length) = checked_range(&chip, offset, length, false)?;
            let bad = scan_if_nand(&mut session.programmer, &chip)?;
            let segments = map_segments(&chip, offset, length, &bad, bad_block_policy)?;
            let mut stages = Vec::new();
            stages.push(timed("erase", length as u64, || {
                erase_segments(&mut session.programmer, &chip, &segments)
            })?);
            if !no_blank_check {
                stages.push(timed("blank-check", length as u64, || {
                    blank_segments(&mut session.programmer, &segments, false)
                })?);
            }
            emit_result(cli.json, &chip, &id, &stages, json!({"bad_blocks": bad}))?;
        }
        Command::Program {
            target,
            input,
            offset,
            input_offset,
            length,
            raw,
            no_erase,
            no_blank_check,
            no_verify,
            no_skip_blank_pages,
            bad_block_policy,
        } => {
            let (mut session, chip, id) = open_target(&database, &target)?;
            let input_size = std::fs::metadata(&input)
                .with_context(|| format!("inspect {}", input.display()))?
                .len();
            let length = selected_input_length(input_size, input_offset, length)?;
            let (offset, protocol_length) = checked_range(&chip, offset, Some(length), raw)?;
            if length != protocol_length as u64 {
                bail!("selected input length exceeds protocol range");
            }
            let skip_blank_pages = !no_skip_blank_pages;
            if skip_blank_pages && no_erase {
                bail!(
                    "all-FF page skipping is only safe after erase; remove --no-erase or pass --no-skip-blank-pages"
                );
            }
            if skip_blank_pages && !session.programmer.flash_skip_blank_pages_supported() {
                bail!("connected firmware does not advertise all-FF page skipping");
            }
            let bad = scan_if_nand(&mut session.programmer, &chip)?;
            let segments = map_segments(&chip, offset, protocol_length, &bad, bad_block_policy)?;
            let mut stages = Vec::new();
            if !no_erase {
                stages.push(timed("erase", length, || {
                    erase_segments(&mut session.programmer, &chip, &segments)
                })?);
                if !no_blank_check {
                    stages.push(timed("blank-check", length, || {
                        blank_segments(&mut session.programmer, &segments, raw)
                    })?);
                }
            }
            stages.push(timed("program", length, || {
                program_segments(
                    &mut session.programmer,
                    &input,
                    input_offset,
                    &segments,
                    raw,
                    skip_blank_pages,
                )
            })?);
            if !no_verify {
                stages.push(timed("verify", length, || {
                    verify_segments(
                        &mut session.programmer,
                        &input,
                        input_offset,
                        &segments,
                        raw,
                    )
                })?);
            }
            emit_result(
                cli.json,
                &chip,
                &id,
                &stages,
                json!({
                    "input": input, "bad_blocks": bad, "skip_blank_pages": skip_blank_pages,
                }),
            )?;
        }
        Command::Verify {
            target,
            input,
            offset,
            input_offset,
            length,
            raw,
            bad_block_policy,
        } => {
            let (mut session, chip, id) = open_target(&database, &target)?;
            let input_size = std::fs::metadata(&input)?.len();
            let length = selected_input_length(input_size, input_offset, length)?;
            let (offset, protocol_length) = checked_range(&chip, offset, Some(length), raw)?;
            let bad = scan_if_nand(&mut session.programmer, &chip)?;
            let segments = map_segments(&chip, offset, protocol_length, &bad, bad_block_policy)?;
            let stage = timed("verify", length, || {
                verify_segments(
                    &mut session.programmer,
                    &input,
                    input_offset,
                    &segments,
                    raw,
                )
            })?;
            emit_result(
                cli.json,
                &chip,
                &id,
                &[stage],
                json!({"input": input, "bad_blocks": bad}),
            )?;
        }
        Command::BlankCheck {
            target,
            offset,
            length,
            raw,
        } => {
            let (mut session, chip, id) = open_target(&database, &target)?;
            let (offset, length) = checked_range(&chip, offset, length, raw)?;
            let stage = timed("blank-check", length as u64, || {
                session
                    .programmer
                    .blank_check(offset, length, raw, progress())
            })?;
            emit_result(cli.json, &chip, &id, &[stage], json!({}))?;
        }
        Command::UsbBenchmark {
            direction,
            total,
            verify,
        } => {
            let total = u32::try_from(total).context("USB benchmark total exceeds 4 GiB")?;
            let mut session = connect()?;
            let mut reports = Vec::new();
            if matches!(direction, UsbDirection::In | UsbDirection::Both) {
                let elapsed =
                    session
                        .programmer
                        .usb_benchmark(false, total, verify, progress())?;
                reports.push(stage("usb-in", total as u64, elapsed));
            }
            if matches!(direction, UsbDirection::Out | UsbDirection::Both) {
                let elapsed =
                    session
                        .programmer
                        .usb_benchmark(true, total, verify, progress())?;
                reports.push(stage("usb-out", total as u64, elapsed));
            }
            if cli.json {
                print_json(&reports)?;
            } else {
                print_stages(&reports);
            }
        }
        Command::ProjectValidate { project } => {
            let recipe = ProjectRecipe::load(&project)?;
            let report = recipe.validate(&database)?;
            if cli.json {
                print_json(&report)?;
            } else {
                println!("Project is valid; image end 0x{:X}", report.image_end);
            }
        }
        Command::ProjectRun { project } => {
            let recipe = ProjectRecipe::load(&project)?;
            recipe.validate(&database)?;
            run_project(&database, &recipe, cli.json)?;
        }
        Command::FirmwareUpdate { input, version } => {
            let image =
                std::fs::read(&input).with_context(|| format!("read {}", input.display()))?;
            let mut session = connect()?;
            let stage = timed("firmware-update", image.len() as u64, || {
                session
                    .programmer
                    .firmware_update(&image, None, version, progress())
            })?;
            if cli.json {
                print_json(&stage)?;
            } else {
                print_stages(&[stage]);
            }
        }
    }
    Ok(())
}

fn connect() -> Result<Session> {
    let cancellation = install_ctrl_c_handler()?;
    trace("Opening WinUSB programmer");
    cancellation.store(false, Ordering::SeqCst);
    let mut programmer = ProgrammerClient::with_abort_flag(default_transport(), cancellation);
    programmer
        .connect()
        .context("connect to WinUSB programmer")?;
    trace(&format!(
        "Connected; firmware {}, maximum payload {}",
        programmer.snapshot.firmware_version,
        programmer.maximum_payload()
    ));
    Ok(Session { programmer })
}

fn install_ctrl_c_handler() -> Result<Arc<AtomicBool>> {
    let flag = CANCEL_FLAG
        .get_or_init(|| Arc::new(AtomicBool::new(false)))
        .clone();
    if CTRL_C_INSTALLED.get().is_none() {
        let handler_flag = flag.clone();
        ctrlc::set_handler(move || {
            handler_flag.store(true, Ordering::SeqCst);
        })
        .context("install Ctrl+C cancellation handler")?;
        let _ = CTRL_C_INSTALLED.set(());
    }
    Ok(flag)
}

fn open_target(
    database: &ChipDatabase,
    args: &TargetArgs,
) -> Result<(Session, ChipDefinition, Vec<u8>)> {
    let chip = find_chip(database, &args.chip)?.clone();
    if !chip.programmable {
        bail!(
            "{} is identification-only: {}",
            chip.name,
            chip.support_reason
        );
    }
    if args.stability_reads == 0 {
        bail!("--stability-reads must be non-zero");
    }
    let mut session = connect()?;
    trace(&format!("Configuring target {}", chip.name));
    let id = session
        .programmer
        .configure_chip_with_ecc(
            &chip,
            !args.no_adaptive,
            args.max_frequency,
            args.bus_width,
            args.stability_reads,
            args.ecc.enabled(),
            true,
        )
        .with_context(|| format!("configure {}", chip.name))?;
    trace(&format!("Target configured; JEDEC ID {}", format_id(&id)));
    session.programmer.refresh_target_state()?;
    trace(&format!(
        "Target state: {} mV, {} kHz",
        session.programmer.snapshot.measured_voltage_mv,
        session.programmer.snapshot.current_clock_khz
    ));
    Ok((session, chip, id))
}

fn trace(message: &str) {
    if VERBOSE.load(Ordering::Relaxed) {
        eprintln!("[trace] {message}");
    }
}

fn emit_error(json_output: bool, error: &anyhow::Error) {
    let protocol_error = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<ProtocolError>());
    let code = protocol_error
        .map(ProtocolError::code)
        .unwrap_or("command_failed");
    let cancelled = code == "cancelled";
    let details = if let Some(protocol_error) = protocol_error {
        let mut details = serde_json::Map::new();
        if let Some(status) = protocol_error.device_status() {
            details.insert("device_status".into(), json!(status));
        }
        if let Some(detail) = protocol_error.device_detail() {
            details.insert("flash_fault".into(), json!(detail));
        }
        if let Some(opcode) = protocol_error.device_opcode() {
            details.insert("opcode".into(), json!(opcode));
            details.insert(
                "opcode_name".into(),
                json!(qkflash_core::protocol::opcode_name(opcode)),
            );
        }
        details.insert("error_type".into(), json!(protocol_error.to_string()));
        serde_json::Value::Object(details)
    } else {
        json!({
            "causes": error.chain().skip(1).map(ToString::to_string).collect::<Vec<_>>()
        })
    };
    if json_output {
        let report = json!({
            "status": if cancelled { "cancelled" } else { "error" },
            "code": code,
            "message": error.to_string(),
            "cancelled": cancelled,
            "details": details,
        });
        match serde_json::to_string_pretty(&report) {
            Ok(value) => println!("{value}"),
            Err(_) => eprintln!("error [{code}]: {}", error),
        }
    } else {
        eprintln!("error [{code}]: {error:#}");
    }
}

fn find_chip<'a>(database: &'a ChipDatabase, model: &str) -> Result<&'a ChipDefinition> {
    database
        .by_name(model)
        .ok_or_else(|| anyhow!("chip model {model} is not in the database"))
}

fn checked_range(
    chip: &ChipDefinition,
    offset: u64,
    length: Option<u64>,
    raw: bool,
) -> Result<(u32, u32)> {
    let capacity = if raw && chip.kind == FlashKind::Nand {
        let pages = chip.total_size / chip.page_size.max(1) as u64;
        pages * (chip.page_size as u64 + chip.oob_size as u64)
    } else {
        chip.total_size
    };
    let length = length.unwrap_or_else(|| capacity.saturating_sub(offset));
    if length == 0 || offset.checked_add(length).is_none_or(|end| end > capacity) {
        bail!("operation range exceeds {} capacity", chip.capacity_label());
    }
    Ok((
        u32::try_from(offset).context("offset exceeds protocol range")?,
        u32::try_from(length).context("length exceeds protocol range")?,
    ))
}

fn selected_input_length(size: u64, offset: u64, length: Option<u64>) -> Result<u64> {
    if offset > size {
        bail!("input offset exceeds file length");
    }
    let available = size - offset;
    let selected = length.unwrap_or(available);
    if selected == 0 || selected > available {
        bail!("input range exceeds file length");
    }
    Ok(selected)
}

fn scan_if_nand(programmer: &mut ProgrammerClient, chip: &ChipDefinition) -> Result<Vec<u32>> {
    if chip.kind == FlashKind::Nand {
        Ok(programmer.scan_bad_blocks()?)
    } else {
        Ok(vec![])
    }
}

fn map_segments(
    chip: &ChipDefinition,
    offset: u32,
    length: u32,
    bad_blocks: &[u32],
    policy: BadBlockPolicy,
) -> Result<Vec<Segment>> {
    map_segments_with_limit(chip, offset, length, bad_blocks, policy, None)
}

fn map_segments_with_limit(
    chip: &ChipDefinition,
    offset: u32,
    length: u32,
    bad_blocks: &[u32],
    policy: BadBlockPolicy,
    last_block_limit: Option<u64>,
) -> Result<Vec<Segment>> {
    if chip.kind != FlashKind::Nand || policy == BadBlockPolicy::Physical {
        return Ok(vec![Segment {
            physical_address: offset,
            logical_offset: 0,
            length,
        }]);
    }
    let block = chip.block_size.max(1) as u64;
    let start = offset as u64;
    let end = start + length as u64;
    if policy == BadBlockPolicy::Stop {
        let first = start / block;
        let last = (end - 1) / block;
        if let Some(bad) = bad_blocks
            .iter()
            .find(|value| (**value as u64) >= first && (**value as u64) <= last)
        {
            bail!("selected range contains NAND bad block {bad}");
        }
        return Ok(vec![Segment {
            physical_address: offset,
            logical_offset: 0,
            length,
        }]);
    }
    if !start.is_multiple_of(block) {
        bail!("skip-globally requires a block-aligned offset");
    }
    let mut remaining = length as u64;
    let mut logical = 0u64;
    let mut segments: Vec<Segment> = Vec::new();
    let mut physical_block = start / block;
    let last_block = last_block_limit.unwrap_or(chip.total_size / block - 1);
    while remaining > 0 && physical_block <= last_block {
        if !bad_blocks.contains(&(physical_block as u32)) {
            let amount = remaining.min(block) as u32;
            let address = (physical_block * block) as u32;
            if let Some(last) = segments.last_mut() {
                if last.physical_address as u64 + last.length as u64 == address as u64
                    && last.logical_offset + last.length as u64 == logical
                {
                    last.length = last
                        .length
                        .checked_add(amount)
                        .ok_or_else(|| anyhow!("segment exceeds protocol range"))?;
                } else {
                    segments.push(Segment {
                        physical_address: address,
                        logical_offset: logical,
                        length: amount,
                    });
                }
            } else {
                segments.push(Segment {
                    physical_address: address,
                    logical_offset: logical,
                    length: amount,
                });
            }
            logical += amount as u64;
            remaining -= amount as u64;
        }
        physical_block += 1;
    }
    if remaining != 0 {
        bail!("not enough good NAND blocks; {remaining} bytes remain unmapped");
    }
    Ok(segments)
}

fn erase_segments(
    programmer: &mut ProgrammerClient,
    chip: &ChipDefinition,
    segments: &[Segment],
) -> Result<(), qkflash_core::ProtocolError> {
    let block = chip.block_size.max(1);
    for segment in segments {
        let start = segment.physical_address / block * block;
        let end = (segment.physical_address + segment.length).div_ceil(block) * block;
        programmer.erase(start, end - start)?;
    }
    Ok(())
}

fn blank_segments(
    programmer: &mut ProgrammerClient,
    segments: &[Segment],
    raw: bool,
) -> Result<(), qkflash_core::ProtocolError> {
    for segment in segments {
        programmer.blank_check(segment.physical_address, segment.length, raw, progress())?;
    }
    Ok(())
}

fn program_segments(
    programmer: &mut ProgrammerClient,
    path: &Path,
    input_offset: u64,
    segments: &[Segment],
    raw: bool,
    skip_blank_pages: bool,
) -> Result<(), qkflash_core::ProtocolError> {
    let mut input = File::open(path)
        .map_err(qkflash_core::transport::TransportError::Io)
        .map_err(qkflash_core::ProtocolError::Transport)?;
    for segment in segments {
        input
            .seek(SeekFrom::Start(input_offset + segment.logical_offset))
            .map_err(qkflash_core::transport::TransportError::Io)
            .map_err(qkflash_core::ProtocolError::Transport)?;
        programmer.program_reader(
            segment.physical_address,
            &mut input,
            segment.length as u64,
            raw,
            skip_blank_pages,
            progress(),
        )?;
    }
    Ok(())
}

fn verify_segments(
    programmer: &mut ProgrammerClient,
    path: &Path,
    input_offset: u64,
    segments: &[Segment],
    raw: bool,
) -> Result<(), qkflash_core::ProtocolError> {
    let mut input = File::open(path)
        .map_err(qkflash_core::transport::TransportError::Io)
        .map_err(qkflash_core::ProtocolError::Transport)?;
    for segment in segments {
        input
            .seek(SeekFrom::Start(input_offset + segment.logical_offset))
            .map_err(qkflash_core::transport::TransportError::Io)
            .map_err(qkflash_core::ProtocolError::Transport)?;
        programmer.verify_reader(
            segment.physical_address,
            &mut input,
            segment.length as u64,
            raw,
            progress(),
        )?;
    }
    Ok(())
}

fn run_project(database: &ChipDatabase, recipe: &ProjectRecipe, json_output: bool) -> Result<()> {
    let chip = find_chip(database, &recipe.chip.model)?.clone();
    let target = TargetArgs {
        chip: chip.name.clone(),
        max_frequency: recipe.bus.max_frequency_khz,
        bus_width: recipe.bus.preferred_width,
        stability_reads: recipe.bus.stability_reads,
        no_adaptive: !recipe.bus.adaptive,
        ecc: if recipe.nand.internal_ecc {
            EccPolicy::On
        } else {
            EccPolicy::Off
        },
    };
    let (mut session, _, id) = open_target(database, &target)?;
    let bad = scan_if_nand(&mut session.programmer, &chip)?;
    let policy = match recipe.nand.bad_block_policy.as_str() {
        "skip" | "skip-globally" | "partition-skip" => BadBlockPolicy::SkipGlobally,
        "stop" => BadBlockPolicy::Stop,
        other => bail!("project bad-block policy {other} is not supported by the CLI runner"),
    };
    let erase = recipe
        .actions
        .iter()
        .any(|action| action == "erase" || action == "erase-if-required");
    let blank = recipe.actions.iter().any(|action| action == "blank-check");
    let program = recipe.actions.iter().any(|action| action == "program");
    let verify = recipe.actions.iter().any(|action| action == "verify");
    if program
        && recipe.nand.skip_blank_pages
        && !session.programmer.flash_skip_blank_pages_supported()
    {
        bail!("connected firmware does not advertise all-FF page skipping");
    }
    let mut reports = Vec::new();
    for input_spec in &recipe.inputs {
        let size = std::fs::metadata(&input_spec.file)?.len();
        let length = selected_input_length(
            size,
            input_spec.file_offset,
            (input_spec.length != 0).then_some(input_spec.length),
        )?;
        let (_, length32) = checked_range(
            &chip,
            input_spec.flash_offset,
            Some(length),
            recipe.nand.data_layout == "main+oob",
        )?;
        let partition_last_block = if recipe.nand.bad_block_policy == "partition-skip" {
            let end = input_spec
                .flash_offset
                .checked_add(length)
                .ok_or_else(|| anyhow!("project input range overflow"))?;
            Some(
                recipe
                    .nand
                    .partitions
                    .iter()
                    .find(|partition| {
                        let block_size = chip.block_size.max(1) as u64;
                        let start = partition.start_block as u64 * block_size;
                        let partition_end = (partition.last_block as u64 + 1) * block_size;
                        input_spec.flash_offset >= start && end <= partition_end
                    })
                    .ok_or_else(|| anyhow!("project input is not contained by a NAND partition"))?
                    .last_block as u64,
            )
        } else {
            None
        };
        let segments = map_segments_with_limit(
            &chip,
            input_spec.flash_offset as u32,
            length32,
            &bad,
            policy,
            partition_last_block,
        )?;
        if erase {
            reports.push(timed("erase", length, || {
                erase_segments(&mut session.programmer, &chip, &segments)
            })?);
        }
        if blank {
            reports.push(timed("blank-check", length, || {
                blank_segments(
                    &mut session.programmer,
                    &segments,
                    recipe.nand.data_layout == "main+oob",
                )
            })?);
        }
        if program {
            if recipe.nand.skip_blank_pages && !erase {
                bail!("project requests FF-page skipping without erase");
            }
            reports.push(timed("program", length, || {
                program_segments(
                    &mut session.programmer,
                    &input_spec.file,
                    input_spec.file_offset,
                    &segments,
                    recipe.nand.data_layout == "main+oob",
                    recipe.nand.skip_blank_pages,
                )
            })?);
        }
        if verify {
            reports.push(timed("verify", length, || {
                verify_segments(
                    &mut session.programmer,
                    &input_spec.file,
                    input_spec.file_offset,
                    &segments,
                    recipe.nand.data_layout == "main+oob",
                )
            })?);
        }
    }
    emit_result(
        json_output,
        &chip,
        &id,
        &reports,
        json!({"bad_blocks": bad}),
    )
}

fn timed<E>(
    name: &str,
    bytes: u64,
    action: impl FnOnce() -> std::result::Result<(), E>,
) -> Result<StageReport>
where
    E: std::error::Error + Send + Sync + 'static,
{
    let started = Instant::now();
    action().map_err(anyhow::Error::new)?;
    Ok(stage(name, bytes, started.elapsed()))
}

fn stage(name: &str, bytes: u64, elapsed: Duration) -> StageReport {
    StageReport {
        name: name.into(),
        seconds: elapsed.as_secs_f64(),
        bytes,
        mib_per_second: rate(bytes, elapsed),
    }
}

fn rate(bytes: u64, elapsed: Duration) -> f64 {
    bytes as f64 / 1024.0 / 1024.0 / elapsed.as_secs_f64().max(0.000_001)
}

fn progress() -> impl FnMut(OperationProgress) {
    let mut last = u64::MAX;
    move |value| {
        let percent = value
            .completed
            .saturating_mul(100)
            .checked_div(value.total)
            .unwrap_or(100);
        if percent == 100 || percent / 5 != last / 5 {
            eprintln!(
                "{}: {:3}% ({}/{}) {:.2} MiB/s",
                value.operation,
                percent,
                value.completed,
                value.total,
                value.bytes_per_second as f64 / 1024.0 / 1024.0
            );
            last = percent;
        }
    }
}

fn emit_result(
    json_output: bool,
    chip: &ChipDefinition,
    id: &[u8],
    stages: &[StageReport],
    extra: serde_json::Value,
) -> Result<()> {
    let total_seconds: f64 = stages.iter().map(|stage| stage.seconds).sum();
    if json_output {
        print_json(
            &json!({"status":"success", "model":chip.name, "jedec_id":format_id(id),
            "stages":stages, "total_seconds":total_seconds, "extra":extra}),
        )?;
    } else {
        println!("Model: {}", chip.name);
        println!("JEDEC ID: {}", format_id(id));
        print_stages(stages);
        println!("Total stage time: {:.3} s", total_seconds);
    }
    Ok(())
}

fn print_stages(stages: &[StageReport]) {
    for stage in stages {
        println!(
            "{}: {:.3} s, {:.3} MiB/s",
            stage.name, stage.seconds, stage.mib_per_second
        );
    }
}

fn print_chip(chip: &ChipDefinition) {
    println!("Name: {}", chip.name);
    println!("Manufacturer: {}", chip.manufacturer);
    println!("Type: {}", chip.kind.label());
    println!("JEDEC ID: {}", chip.jedec_hex());
    println!("Voltage: {}", chip.voltage_label());
    println!("Capacity: {}", chip.capacity_label());
    println!(
        "Page/OOB/block: {}/{}/{} bytes",
        chip.page_size, chip.oob_size, chip.block_size
    );
    println!(
        "Support: {}",
        if chip.programmable {
            "programmable"
        } else {
            "ID-only"
        }
    );
}

fn print_device(snapshot: &DeviceSnapshot, programmer: &ProgrammerClient) {
    println!("Connected: {}", snapshot.connected);
    println!("Transport: {}", snapshot.transport);
    println!("Firmware: {}", snapshot.firmware_version);
    println!("Active slot: {}", snapshot.active_slot);
    println!("Maximum payload: {}", programmer.maximum_payload());
    println!("Maximum QSPI: {} kHz", programmer.capabilities.max_qspi_khz);
    println!(
        "Capabilities: 0x{:08X}",
        programmer.capabilities.capability_bits
    );
    println!(
        "FF-page skip: {}",
        programmer.flash_skip_blank_pages_supported()
    );
}

fn print_target(snapshot: &DeviceSnapshot, chip: &ChipDefinition, id: &[u8]) {
    println!("Model: {}", chip.name);
    println!("JEDEC ID: {}", format_id(id));
    println!("Clock: {} kHz", snapshot.current_clock_khz);
    println!(
        "Read/program width: x{}/x{}",
        snapshot.read_width, snapshot.program_width
    );
    println!(
        "VIO: selected {} mV, measured {} mV",
        snapshot.selected_voltage_mv, snapshot.measured_voltage_mv
    );
}

fn ensure_nand(chip: &ChipDefinition) -> Result<()> {
    if chip.kind != FlashKind::Nand {
        bail!("{} is not SPI NAND", chip.name);
    }
    Ok(())
}

fn format_id(id: &[u8]) -> String {
    id.iter()
        .map(|value| format!("{value:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_probe_id(id: &[u8]) -> Vec<u8> {
    let Some(first_id_byte) = id.iter().position(|value| *value != 0xFF && *value != 0x00) else {
        return id.to_vec();
    };
    id[first_id_byte..].to_vec()
}

fn probe_mode_name(mode: u8) -> &'static str {
    match mode {
        1 => "opcode + address",
        2 => "opcode + dummy",
        _ => "standard opcode",
    }
}

fn format_blocks(blocks: &[u32]) -> String {
    if blocks.is_empty() {
        "none".into()
    } else {
        blocks
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn print_json(value: &impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn parse_bus_width(value: &str) -> std::result::Result<u8, String> {
    match value.parse::<u8>() {
        Ok(width @ (1 | 2 | 4)) => Ok(width),
        _ => Err("bus width must be 1, 2 or 4".into()),
    }
}

fn parse_frequency(value: &str) -> std::result::Result<u32, String> {
    let normalized = value.trim().to_ascii_lowercase();
    let (number, multiplier) = if let Some(number) = normalized.strip_suffix("mhz") {
        (number, 1000.0)
    } else if let Some(number) = normalized.strip_suffix("khz") {
        (number, 1.0)
    } else {
        (normalized.as_str(), 1.0)
    };
    let parsed: f64 = number
        .trim()
        .parse()
        .map_err(|_| format!("invalid frequency: {value}"))?;
    let khz = parsed * multiplier;
    if !khz.is_finite() || khz <= 0.0 || khz > u32::MAX as f64 {
        return Err(format!("invalid frequency: {value}"));
    }
    Ok(khz.round() as u32)
}

fn parse_size(value: &str) -> std::result::Result<u64, String> {
    let normalized = value.trim().replace('_', "").to_ascii_lowercase();
    if let Some(hex) = normalized.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).map_err(|_| format!("invalid size: {value}"));
    }
    let suffixes = [
        ("gib", 1024u64.pow(3)),
        ("mib", 1024u64.pow(2)),
        ("kib", 1024),
        ("gb", 1000u64.pow(3)),
        ("mb", 1000u64.pow(2)),
        ("kb", 1000),
        ("g", 1024u64.pow(3)),
        ("m", 1024u64.pow(2)),
        ("k", 1024),
    ];
    for (suffix, multiplier) in suffixes {
        if let Some(number) = normalized.strip_suffix(suffix) {
            let parsed: f64 = number
                .trim()
                .parse()
                .map_err(|_| format!("invalid size: {value}"))?;
            let bytes = parsed * multiplier as f64;
            if bytes.is_finite() && bytes >= 0.0 && bytes <= u64::MAX as f64 {
                return Ok(bytes.round() as u64);
            }
            return Err(format!("invalid size: {value}"));
        }
    }
    normalized
        .parse()
        .map_err(|_| format!("invalid size: {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes_and_frequencies() {
        assert_eq!(parse_size("128MiB").unwrap(), 134_217_728);
        assert_eq!(parse_size("0x20000").unwrap(), 131_072);
        assert_eq!(parse_frequency("72MHz").unwrap(), 72_000);
        assert_eq!(parse_frequency("43.2MHz").unwrap(), 43_200);
    }

    #[test]
    fn maps_good_nand_blocks_and_coalesces_runs() {
        let database = ChipDatabase::embedded().unwrap();
        let chip = database.by_name("W25N01GV").unwrap();
        let segments = map_segments(
            chip,
            0,
            chip.block_size * 3,
            &[1],
            BadBlockPolicy::SkipGlobally,
        )
        .unwrap();
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].physical_address, 0);
        assert_eq!(segments[0].length, chip.block_size);
        assert_eq!(segments[1].physical_address, chip.block_size * 2);
        assert_eq!(segments[1].length, chip.block_size * 2);
    }

    #[test]
    fn stop_policy_rejects_bad_block() {
        let database = ChipDatabase::embedded().unwrap();
        let chip = database.by_name("W25N01GV").unwrap();
        assert!(map_segments(chip, 0, chip.block_size * 2, &[1], BadBlockPolicy::Stop).is_err());
    }

    #[test]
    fn partition_skip_never_spills_past_partition_end() {
        let database = ChipDatabase::embedded().unwrap();
        let chip = database.by_name("W25N01GV").unwrap();
        assert!(
            map_segments_with_limit(
                chip,
                chip.block_size * 4,
                chip.block_size * 2,
                &[4],
                BadBlockPolicy::SkipGlobally,
                Some(5),
            )
            .is_err()
        );
    }
}

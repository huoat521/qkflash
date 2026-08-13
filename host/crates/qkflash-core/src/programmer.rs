use crate::{
    ChipDefinition, DeviceSnapshot, FlashKind, OperationProgress,
    profile::{ProfileOptions, build_profile, profile_bus_widths},
    protocol::{Capabilities, MAX_PAYLOAD, Protocol, ProtocolError, crc32, op},
    transport::Transport,
};
use std::{
    io::{Cursor, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const CAP_FLASH_READ_STREAM: u32 = 1 << 21;
const CAP_FLASH_WRITE_STREAM: u32 = 1 << 22;
const CAP_FLASH_SKIP_BLANK_PAGES: u32 = 1 << 23;
const CAP_USB_BENCHMARK: u32 = 1 << 18;
const CAP_USB_STREAM_BENCHMARK: u32 = 1 << 19;
const CAP_USB_STREAM_VERIFY_MODE: u32 = 1 << 20;
const CAP_SPECIFIED_VOLTAGE_PROBE: u32 = 1 << 24;
const CANCELLABLE_STREAM_CHUNK: u32 = 1024 * 1024;
// Enough outstanding requests that a host scheduling hiccup cannot leave the
// endpoint without work. Measured throughput is flat from two buffers upward
// because the device, not the host, sets the pace; the extra depth is margin
// for a loaded machine.
const STREAM_BATCH_BUFFERS: usize = 4;

#[derive(Clone, Copy)]
struct FirmwareLayout {
    factory_size: usize,
    application_size: usize,
    application_offsets: [usize; 2],
}

fn firmware_layout(version: &str) -> FirmwareLayout {
    let version = version.to_ascii_lowercase();
    if version.contains("at32") {
        FirmwareLayout {
            factory_size: 256 * 1024,
            application_size: 116 * 1024,
            application_offsets: [0x5000, 0x22000],
        }
    } else if version.contains("u595") {
        FirmwareLayout {
            factory_size: 2 * 1024 * 1024,
            application_size: 896 * 1024,
            application_offsets: [0x20000, 0x100000],
        }
    } else {
        // The remaining supported dual-slot target is STM32F723.
        FirmwareLayout {
            factory_size: 512 * 1024,
            application_size: 192 * 1024,
            application_offsets: [0x10000, 0x40000],
        }
    }
}

fn image_slot(image: &[u8], application_size: usize, base: usize, slot: u32) -> Option<u32> {
    if image.len() < 8 {
        return None;
    }
    let reset = u32::from_le_bytes(image[4..8].try_into().ok()?) & !1;
    let end = base.checked_add(application_size)?;
    (reset as usize >= base && (reset as usize) < end).then_some(slot)
}

/// Field AT32 firmware validated reset SP with `sp < 0x20019800`, rejecting the
/// conventional exclusive SRAM top (`0x20019800`) used by GCC-linked images and
/// failing at FW_COMMIT.  Nudge that single vector word down by one word so
/// USB updates still succeed before those units are refreshed.
fn normalize_at32_reset_sp(image: &mut [u8]) {
    const SRAM_END: u32 = 0x2001_9800;
    const COMPAT_SP: u32 = 0x2001_97FC;
    if image.len() < 4 {
        return;
    }
    let sp = u32::from_le_bytes(image[0..4].try_into().unwrap());
    if sp == SRAM_END {
        image[0..4].copy_from_slice(&COMPAT_SP.to_le_bytes());
    }
}

fn trim_image_padding(mut image: Vec<u8>) -> Vec<u8> {
    while image.len() > 8 && image.last() == Some(&0xff) {
        image.pop();
    }
    image
}

fn prepare_firmware_image(
    input: &[u8],
    version: &str,
    active_slot: u32,
    requested_slot: Option<u32>,
) -> Result<(Vec<u8>, u32), ProtocolError> {
    let layout = firmware_layout(version);
    if active_slot > 1 {
        return Err(ProtocolError::InvalidFirmwareImage(
            "the connected firmware did not report an active A/B slot".into(),
        ));
    }
    let target_slot = requested_slot.unwrap_or(active_slot ^ 1);
    if target_slot > 1 {
        return Err(ProtocolError::InvalidFirmwareImage(
            "target slot must be A (0) or B (1)".into(),
        ));
    }
    if target_slot == active_slot {
        return Err(ProtocolError::InvalidFirmwareImage(
            "the active slot cannot be overwritten; choose the inactive slot".into(),
        ));
    }

    let mut image = if input.len() == layout.factory_size {
        let offset = layout.application_offsets[target_slot as usize];
        let end = offset + layout.application_size;
        input[offset..end].to_vec()
    } else {
        if input.is_empty() || input.len() > layout.application_size {
            return Err(ProtocolError::InvalidFirmwareImage(format!(
                "expected an application image up to {} KiB or a {} KiB factory image, got {} bytes",
                layout.application_size / 1024,
                layout.factory_size / 1024,
                input.len()
            )));
        }
        input.to_vec()
    };
    image = trim_image_padding(image);
    if version.to_ascii_lowercase().contains("at32") {
        normalize_at32_reset_sp(&mut image);
    }

    let expected_base = layout.application_offsets[target_slot as usize] + 0x0800_0000;
    let detected_slot = image_slot(&image, layout.application_size, expected_base, target_slot);
    if detected_slot != Some(target_slot) {
        return Err(ProtocolError::InvalidFirmwareImage(format!(
            "application vector table does not match slot {}; build the image for that slot",
            if target_slot == 0 { "A" } else { "B" }
        )));
    }
    Ok((image, target_slot))
}

pub struct ProgrammerClient {
    protocol: Protocol<Box<dyn Transport>>,
    pub capabilities: Capabilities,
    pub snapshot: DeviceSnapshot,
    max_payload: usize,
    flash_configured: bool,
    abort_requested: Arc<AtomicBool>,
}

impl ProgrammerClient {
    pub fn new(transport: Box<dyn Transport>) -> Self {
        Self::with_abort_flag(transport, Arc::new(AtomicBool::new(false)))
    }

    pub fn with_abort_flag(
        transport: Box<dyn Transport>,
        abort_requested: Arc<AtomicBool>,
    ) -> Self {
        Self {
            protocol: Protocol::new(transport),
            capabilities: Capabilities::default(),
            snapshot: DeviceSnapshot {
                transport: "WinUSB".into(),
                ..Default::default()
            },
            max_payload: MAX_PAYLOAD,
            flash_configured: false,
            abort_requested,
        }
    }

    pub fn clear_abort(&self) {
        self.abort_requested.store(false, Ordering::SeqCst);
    }

    pub fn request_abort(&self) {
        self.abort_requested.store(true, Ordering::SeqCst);
    }

    fn check_abort(&mut self) -> Result<(), ProtocolError> {
        if self.abort_requested.load(Ordering::SeqCst) {
            let _ = self.protocol.transact(op::ABORT, 0, 0, &[]);
            return Err(ProtocolError::Cancelled);
        }
        Ok(())
    }

    pub fn connect(&mut self) -> Result<DeviceSnapshot, ProtocolError> {
        self.protocol.open()?;
        let (version, slot) = self.protocol.transact(op::GET_VERSION, 0, 0, &[])?;
        self.snapshot.connected = true;
        self.snapshot.firmware_version = String::from_utf8_lossy(&version)
            .trim_end_matches('\0')
            .to_string();
        self.snapshot.active_slot = slot;
        if let Ok((bytes, _)) = self.protocol.transact(op::GET_CAPS, 0, 0, &[]) {
            if let Some(caps) = Capabilities::parse(&bytes) {
                self.max_payload = (caps.max_payload as usize).clamp(1, MAX_PAYLOAD);
                self.capabilities = caps;
            }
        }
        /* USB re-open does not reset the MCU.  Clear any profile left from the
         * previous session so detect / configure start from a known idle bus. */
        let _ = self.release_flash();
        Ok(self.snapshot.clone())
    }

    pub fn disconnect(&mut self) {
        if self.protocol.is_open() {
            let _ = self.release_flash();
        }
        self.force_disconnect();
    }

    /// Drop the transport handle without talking to the device.  Use after a
    /// reboot (firmware commit) or when the USB link is already dead so a
    /// RELEASE_FLASH attempt cannot hang on a stale pipe.
    pub fn force_disconnect(&mut self) {
        self.protocol.close();
        self.flash_configured = false;
        self.max_payload = MAX_PAYLOAD;
        self.capabilities = Capabilities::default();
        self.snapshot = DeviceSnapshot {
            transport: "WinUSB".into(),
            ..Default::default()
        };
    }

    /// Cheap liveness check used by the Studio UI.  A transport failure marks
    /// the session disconnected so unplug / reboot is reflected without a
    /// manual Disconnect click.
    pub fn poll_connection(&mut self) -> DeviceSnapshot {
        if !self.snapshot.connected {
            return self.snapshot.clone();
        }
        if !self.protocol.is_open() {
            self.force_disconnect();
            return self.snapshot.clone();
        }
        match self.protocol.transact(op::GET_VERSION, 0, 0, &[]) {
            Ok((version, slot)) => {
                self.snapshot.firmware_version = String::from_utf8_lossy(&version)
                    .trim_end_matches('\0')
                    .to_string();
                self.snapshot.active_slot = slot;
                self.snapshot.clone()
            }
            Err(_) => {
                self.force_disconnect();
                self.snapshot.clone()
            }
        }
    }

    pub fn maximum_payload(&self) -> usize {
        self.max_payload
    }

    pub fn flash_skip_blank_pages_supported(&self) -> bool {
        self.capabilities.capability_bits & CAP_FLASH_SKIP_BLANK_PAGES != 0
    }

    pub fn specified_voltage_probe_supported(&self) -> bool {
        self.capabilities.capability_bits & CAP_SPECIFIED_VOLTAGE_PROBE != 0
    }

    pub fn usb_benchmark_supported(&self) -> bool {
        self.capabilities.capability_bits & CAP_USB_BENCHMARK != 0
    }

    pub fn flash_stream_supported(&self) -> bool {
        self.capabilities.capability_bits & (CAP_FLASH_READ_STREAM | CAP_FLASH_WRITE_STREAM) != 0
    }

    pub fn target_enable(&mut self, enabled: bool, expected_mv: u32) -> Result<(), ProtocolError> {
        self.protocol
            .transact(op::TARGET_ENABLE, enabled as u32, expected_mv, &[])?;
        if !enabled {
            self.flash_configured = false;
            self.snapshot.nand_ecc_enabled = None;
        }
        self.snapshot.target_enabled = enabled;
        self.snapshot.selected_voltage_mv = if enabled { expected_mv } else { 0 };
        Ok(())
    }

    pub fn refresh_target_state(&mut self) -> Result<DeviceSnapshot, ProtocolError> {
        let (payload, _) = self.protocol.transact(op::GET_TARGET_STATE, 0, 0, &[])?;
        if payload.len() != 4 {
            return Err(ProtocolError::InvalidPayload);
        }
        self.snapshot.target_enabled = payload[0] != 0;
        self.snapshot.selected_voltage_mv = match payload[1] {
            18 => 1800,
            33 => 3300,
            _ => 0,
        };
        self.snapshot.measured_voltage_mv = u16::from_le_bytes([payload[2], payload[3]]) as u32;
        Ok(self.snapshot.clone())
    }

    /// Probe the standard JEDEC RDID command at one explicitly selected
    /// voltage.  This intentionally does not try the other voltage and does
    /// not load a chip-specific profile; the caller can match the returned ID
    /// against its database before configuring the target for normal I/O.
    pub fn auto_probe_id(
        &mut self,
        expected_mv: u32,
        length: u32,
        mode: u8,
    ) -> Result<Vec<u8>, ProtocolError> {
        if (expected_mv != 1800 && expected_mv != 3300) || !(1..=16).contains(&length) || mode > 2 {
            return Err(ProtocolError::InvalidPayload);
        }
        if self.capabilities.capability_bits != 0
            && self.capabilities.capability_bits & CAP_SPECIFIED_VOLTAGE_PROBE == 0
        {
            return Err(ProtocolError::device_status_code(6));
        }
        /* Leave any previous chip profile first.  This prevents the generic
         * probe from having to issue a profile-specific exit-4-byte or write
         * command while it is switching to the read-only probe path. */
        self.release_flash()?;
        self.target_enable(true, expected_mv)?;
        let (id, _) = self.protocol.transact(
            op::AUTO_PROBE_ID,
            expected_mv,
            ((mode as u32) << op::AUTO_PROBE_MODE_SHIFT) | length,
            &[],
        )?;
        if id.len() != length as usize {
            return Err(ProtocolError::InvalidPayload);
        }
        Ok(id)
    }

    pub fn configure_chip(
        &mut self,
        chip: &ChipDefinition,
        adaptive: bool,
        max_frequency_khz: u32,
        preferred_width: u8,
        stability_reads: u8,
    ) -> Result<Vec<u8>, ProtocolError> {
        self.configure_chip_with_ecc(
            chip,
            adaptive,
            max_frequency_khz,
            preferred_width,
            stability_reads,
            true,
            true,
        )
    }

    pub fn configure_chip_with_ecc(
        &mut self,
        chip: &ChipDefinition,
        adaptive: bool,
        max_frequency_khz: u32,
        preferred_width: u8,
        stability_reads: u8,
        nand_ecc: bool,
        /* When false, only JEDEC ID is re-checked after SET_PROFILE.  Detect
         * confirm uses this so a NAND page with uncorrectable ECC at address 0
         * does not turn a successful ID match into status 10. */
        sample_read: bool,
    ) -> Result<Vec<u8>, ProtocolError> {
        if self.capabilities.profile_version != 0 && self.capabilities.profile_version != 4 {
            return Err(ProtocolError::InvalidPayload);
        }
        /* NAND data samples are not a reliable configure gate: pages written
         * with ECC off fail on-die ECC checks and used to block erase/program
         * at preflight.  JEDEC stability is enough here. */
        let sample_read = sample_read && chip.kind != FlashKind::Nand;
        self.target_enable(true, chip.voltage_mv)?;
        let maximum = if self.capabilities.max_qspi_khz > 0 {
            max_frequency_khz.min(self.capabilities.max_qspi_khz)
        } else {
            max_frequency_khz
        };
        let mut widths = vec![preferred_width];
        if preferred_width != 1 {
            widths.push(1);
        }
        let mut last_error = ProtocolError::InvalidPayload;
        /* AT32 QSPI cannot clock the NAND reliably below ~18 MHz.  Detect
         * confirm used to pass max=1 MHz, which started below this floor and
         * never stepped upward — every confirm then failed with status 10. */
        let minimum_frequency = if self.snapshot.firmware_version.contains("at32") {
            18_000
        } else {
            1_000
        };
        for width in widths {
            let mut frequency = maximum.max(minimum_frequency);
            loop {
                self.check_abort()?;
                let profile = build_profile(
                    chip,
                    ProfileOptions {
                        maximum_bus_width: width,
                        maximum_frequency_khz: frequency,
                        spi_mode: None,
                        nand_ecc: Some(nand_ecc),
                    },
                )
                .map_err(|_| ProtocolError::InvalidPayload)?;
                match self.protocol.transact(op::SET_PROFILE, 0, 0, &profile) {
                    Ok((_, reported_clock)) => {
                        self.flash_configured = true;
                        let mut first = Vec::new();
                        let mut first_sample = Vec::new();
                        let mut stable = true;
                        let mut io_error: Option<ProtocolError> = None;
                        /* One NAND page is enough to prove the data path; a
                         * 32 KiB sample spanned many pages and any single
                         * uncorrectable ECC aborted the whole configure. */
                        let sample_size = if chip.kind == FlashKind::Nand {
                            chip.page_size.max(1)
                        } else {
                            self.max_payload.min(32 * 1024) as u32
                        };
                        for index in 0..stability_reads.max(1) {
                            if let Err(error) = self.check_abort() {
                                return Err(error);
                            }
                            let id_result = self.protocol.transact(op::PROBE_ID, 16, 0, &[]);
                            let mut id = match id_result {
                                Ok((id, _)) => id,
                                Err(error) => {
                                    io_error = Some(error);
                                    stable = false;
                                    break;
                                }
                            };
                            if chip.id_method == "opcode_dummy" && !chip.id.is_empty() {
                                if let Some(offset) = id
                                    .windows(chip.id.len())
                                    .position(|window| window == chip.id)
                                    .filter(|offset| *offset <= 2)
                                {
                                    id.drain(..offset);
                                }
                            }
                            if index == 0 {
                                first = id;
                            } else if id != first {
                                stable = false;
                                break;
                            }
                            if sample_read {
                                match self.protocol.transact(
                                    op::READ,
                                    0,
                                    sample_size,
                                    &[],
                                ) {
                                    Ok((sample, _)) => {
                                        if index == 0 {
                                            first_sample = sample;
                                        } else if sample != first_sample {
                                            stable = false;
                                            break;
                                        }
                                    }
                                    Err(error) => {
                                        io_error = Some(error);
                                        stable = false;
                                        break;
                                    }
                                }
                            }
                        }
                        let id_matched = first.starts_with(&chip.id);
                        /* At the safest width/clock, accept an ID match even if
                         * the optional data sample still fails (common when the
                         * first NAND page reports uncorrectable ECC). */
                        let accept = id_matched
                            && (stable
                                || (sample_read
                                    && io_error.is_some()
                                    && width <= 1
                                    && frequency <= minimum_frequency));
                        if accept {
                            let (read_width, program_width) = profile_bus_widths(&profile);
                            self.snapshot.selected_chip = Some(chip.into());
                            self.snapshot.current_clock_khz = if reported_clock != 0 {
                                reported_clock
                            } else if self.snapshot.firmware_version.contains("at32") {
                                match frequency {
                                    72_000.. => 72_000,
                                    54_000.. => 54_000,
                                    43_200.. => 43_200,
                                    36_000.. => 36_000,
                                    27_000.. => 27_000,
                                    21_600.. => 21_600,
                                    _ => 18_000,
                                }
                            } else {
                                frequency
                            };
                            self.snapshot.read_width = read_width;
                            self.snapshot.program_width = program_width;
                            self.snapshot.nand_ecc_enabled =
                                (chip.kind == FlashKind::Nand).then_some(nand_ecc);
                            return Ok(first);
                        }
                        last_error = if let Some(error) = io_error {
                            error
                        } else if id_matched {
                            ProtocolError::UnstableJedecId
                        } else if !first.is_empty() {
                            ProtocolError::JedecIdMismatch {
                                expected: hex::encode_upper(&chip.id),
                                actual: hex::encode_upper(&first),
                            }
                        } else {
                            ProtocolError::UnstableJedecId
                        };
                    }
                    Err(error) => last_error = error,
                }
                let _ = self.release_flash();
                if !adaptive || frequency <= minimum_frequency {
                    break;
                }
                frequency = (frequency / 2).max(minimum_frequency);
                /* Recover from a partial high-speed NAND transaction before
                 * testing the next fallback setting. */
                self.target_enable(false, 0)?;
                std::thread::sleep(Duration::from_millis(20));
                self.target_enable(true, chip.voltage_mv)?;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        Err(last_error)
    }

    pub fn probe_id(&mut self) -> Result<Vec<u8>, ProtocolError> {
        self.protocol
            .transact(op::PROBE_ID, 16, 0, &[])
            .map(|v| v.0)
    }

    pub fn read(
        &mut self,
        address: u32,
        size: u32,
        raw: bool,
        progress: impl FnMut(OperationProgress),
    ) -> Result<Vec<u8>, ProtocolError> {
        let mut output = Vec::with_capacity(size as usize);
        self.read_to_writer(address, size, raw, &mut output, progress)?;
        Ok(output)
    }

    pub fn read_to_writer(
        &mut self,
        mut address: u32,
        mut size: u32,
        raw: bool,
        writer: &mut impl Write,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        if self.capabilities.capability_bits & CAP_FLASH_READ_STREAM != 0
            && size as usize > self.max_payload
        {
            let total = size as u64;
            let started = Instant::now();
            let mut completed = 0u32;
            while completed < size {
                self.check_abort()?;
                let chunk = (size - completed).min(CANCELLABLE_STREAM_CHUNK);
                self.read_stream_to_writer(
                    address + completed,
                    chunk,
                    raw,
                    writer,
                    &mut progress,
                    completed as u64,
                    total,
                    started,
                )?;
                completed += chunk;
            }
            return Ok(());
        }
        let total = size as u64;
        let started = Instant::now();
        while size > 0 {
            self.check_abort()?;
            let chunk = size.min(self.max_payload as u32);
            let (payload, _) = self.protocol.transact(
                if raw { op::READ_RAW } else { op::READ },
                address,
                chunk,
                &[],
            )?;
            if payload.len() != chunk as usize {
                return Err(ProtocolError::InvalidPayload);
            }
            writer.write_all(&payload).map_err(|error| {
                ProtocolError::Transport(crate::transport::TransportError::Io(error))
            })?;
            address += chunk;
            size -= chunk;
            emit_progress(
                &mut progress,
                "Read",
                total - size as u64,
                total,
                started,
                "Reading flash",
            );
        }
        Ok(())
    }

    fn read_stream_to_writer(
        &mut self,
        address: u32,
        size: u32,
        raw: bool,
        writer: &mut impl Write,
        mut progress: impl FnMut(OperationProgress),
        progress_base: u64,
        progress_total: u64,
        started: Instant,
    ) -> Result<(), ProtocolError> {
        self.check_abort()?;
        let options = [if raw { 1 } else { 0 }, 0, 0, 0];
        let (payload, device_chunk) =
            self.protocol
                .transact(op::FLASH_READ_STREAM_BEGIN, address, size, &options)?;
        if !payload.is_empty() || device_chunk == 0 || device_chunk as usize > self.max_payload {
            return Err(ProtocolError::InvalidPayload);
        }
        let mut completed = 0u32;
        let mut buffers = vec![vec![0u8; device_chunk as usize]; STREAM_BATCH_BUFFERS];
        let mut writer_error = None;
        while completed < size {
            let mut chunks = [0usize; STREAM_BATCH_BUFFERS];
            let mut batch_size = 0usize;
            for (index, _buffer) in buffers.iter_mut().enumerate() {
                let remaining = size - completed - batch_size as u32;
                if remaining == 0 {
                    break;
                }
                let chunk = remaining.min(device_chunk) as usize;
                chunks[index] = chunk;
                batch_size += chunk;
            }
            let mut read_buffers: Vec<&mut [u8]> = buffers
                .iter_mut()
                .zip(chunks)
                .filter_map(|(buffer, chunk)| (chunk != 0).then_some(&mut buffer[..chunk]))
                .collect();
            self.protocol.stream_read_batch(&mut read_buffers)?;
            for buffer in read_buffers {
                if writer_error.is_none() {
                    if let Err(error) = writer.write_all(buffer) {
                        writer_error = Some(error);
                    }
                }
            }
            completed += batch_size as u32;
            emit_progress(
                &mut progress,
                "Read",
                progress_base + completed as u64,
                progress_total,
                started,
                "Reading flash",
            );
        }
        let (status_payload, reported) =
            self.protocol
                .transact(op::FLASH_READ_STREAM_STATUS, 0, 0, &[])?;
        if !status_payload.is_empty() || reported != size {
            return Err(ProtocolError::InvalidPayload);
        }
        if let Some(error) = writer_error {
            return Err(ProtocolError::Transport(
                crate::transport::TransportError::Io(error),
            ));
        }
        if self.abort_requested.load(Ordering::SeqCst) {
            return Err(ProtocolError::Cancelled);
        }
        Ok(())
    }

    pub fn program(
        &mut self,
        address: u32,
        data: &[u8],
        raw: bool,
        progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        let mut reader = Cursor::new(data);
        self.program_reader(
            address,
            &mut reader,
            data.len() as u64,
            raw,
            false,
            progress,
        )
    }

    pub fn program_reader(
        &mut self,
        mut address: u32,
        reader: &mut impl Read,
        total: u64,
        raw: bool,
        skip_blank_pages: bool,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        if self.capabilities.capability_bits & CAP_FLASH_WRITE_STREAM != 0
            && total > self.max_payload as u64
            && total <= u32::MAX as u64
        {
            let started = Instant::now();
            let mut completed = 0u64;
            while completed < total {
                self.check_abort()?;
                let chunk = (total - completed).min(CANCELLABLE_STREAM_CHUNK as u64) as u32;
                self.program_stream_reader(
                    address + completed as u32,
                    reader,
                    chunk,
                    raw,
                    skip_blank_pages,
                    &mut progress,
                    completed,
                    total,
                    started,
                )?;
                completed += chunk as u64;
            }
            return Ok(());
        }
        let started = Instant::now();
        let mut completed = 0u64;
        let mut buffer = vec![0u8; self.max_payload];
        while completed < total {
            self.check_abort()?;
            let chunk = ((total - completed) as usize).min(buffer.len());
            reader.read_exact(&mut buffer[..chunk]).map_err(|error| {
                ProtocolError::Transport(crate::transport::TransportError::Io(error))
            })?;
            self.protocol.transact(
                if raw { op::PROGRAM_RAW } else { op::PROGRAM },
                address,
                0,
                &buffer[..chunk],
            )?;
            address += chunk as u32;
            completed += chunk as u64;
            emit_progress(
                &mut progress,
                "Program",
                completed,
                total,
                started,
                "Programming flash",
            );
        }
        Ok(())
    }

    fn program_stream_reader(
        &mut self,
        address: u32,
        reader: &mut impl Read,
        size: u32,
        raw: bool,
        skip_blank_pages: bool,
        mut progress: impl FnMut(OperationProgress),
        progress_base: u64,
        progress_total: u64,
        started: Instant,
    ) -> Result<(), ProtocolError> {
        self.check_abort()?;
        let options = flash_stream_options(
            raw,
            skip_blank_pages,
            self.flash_skip_blank_pages_supported(),
        );
        let (payload, device_chunk) =
            self.protocol
                .transact(op::FLASH_WRITE_STREAM_BEGIN, address, size, &options)?;
        if !payload.is_empty() || device_chunk == 0 || device_chunk as usize > self.max_payload {
            return Err(ProtocolError::InvalidPayload);
        }
        let mut completed = 0u32;
        let mut buffers = vec![vec![0u8; device_chunk as usize]; STREAM_BATCH_BUFFERS];
        while completed < size {
            self.check_abort()?;
            let mut chunks = [0usize; STREAM_BATCH_BUFFERS];
            let mut batch_size = 0usize;
            for (index, buffer) in buffers.iter_mut().enumerate() {
                let remaining = size - completed - batch_size as u32;
                if remaining == 0 {
                    break;
                }
                let chunk = remaining.min(device_chunk) as usize;
                reader.read_exact(&mut buffer[..chunk]).map_err(|error| {
                    ProtocolError::Transport(crate::transport::TransportError::Io(error))
                })?;
                chunks[index] = chunk;
                batch_size += chunk;
            }
            let write_buffers: Vec<&[u8]> = buffers
                .iter()
                .zip(chunks)
                .filter_map(|(buffer, chunk)| (chunk != 0).then_some(&buffer[..chunk]))
                .collect();
            self.protocol.stream_write_batch(&write_buffers)?;
            completed += batch_size as u32;
            emit_progress(
                &mut progress,
                "Program",
                progress_base + completed as u64,
                progress_total,
                started,
                "Programming flash",
            );
        }
        let (status_payload, reported) =
            self.protocol
                .transact(op::FLASH_WRITE_STREAM_STATUS, 0, 0, &[])?;
        if !status_payload.is_empty() || reported != size {
            return Err(ProtocolError::InvalidPayload);
        }
        if self.abort_requested.load(Ordering::SeqCst) {
            return Err(ProtocolError::Cancelled);
        }
        Ok(())
    }

    pub fn erase(&mut self, address: u32, size: u32) -> Result<(), ProtocolError> {
        self.erase_with_progress(address, size, |_| {})
    }

    pub fn erase_with_progress(
        &mut self,
        address: u32,
        size: u32,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        self.check_abort()?;
        /* Bound a long erase into block-sized protocol requests.  This keeps
         * Ctrl+C/UI cancellation responsive while retaining the chip's
         * normal erase geometry.  Unaligned ranges are left to the firmware
         * as one request so its existing validation remains authoritative. */
        let unit = self
            .snapshot
            .selected_chip
            .as_ref()
            .map(|chip| chip.block_size)
            .filter(|block| *block != 0)
            .unwrap_or(size.max(1));
        let total = size as u64;
        let started = Instant::now();
        emit_progress(
            &mut progress,
            "Erase",
            0,
            total,
            started,
            "Erasing destination blocks",
        );
        if size > unit && address % unit == 0 && size % unit == 0 {
            let mut current = address;
            let mut remaining = size;
            while remaining != 0 {
                self.check_abort()?;
                let chunk = remaining.min(unit);
                self.protocol.transact(op::ERASE, current, chunk, &[])?;
                current += chunk;
                remaining -= chunk;
                emit_progress(
                    &mut progress,
                    "Erase",
                    (current - address) as u64,
                    total,
                    started,
                    "Erasing destination blocks",
                );
            }
        } else {
            self.protocol.transact(op::ERASE, address, size, &[])?;
            emit_progress(
                &mut progress,
                "Erase",
                total,
                total,
                started,
                "Erased destination blocks",
            );
        }
        self.check_abort()
    }

    pub fn verify(
        &mut self,
        address: u32,
        expected: &[u8],
        raw: bool,
        progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        let mut reader = Cursor::new(expected);
        self.verify_reader(address, &mut reader, expected.len() as u64, raw, progress)
    }

    pub fn verify_reader(
        &mut self,
        mut address: u32,
        reader: &mut impl Read,
        total: u64,
        raw: bool,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        if self.capabilities.capability_bits & CAP_FLASH_READ_STREAM != 0
            && total > self.max_payload as u64
            && total <= u32::MAX as u64
        {
            self.check_abort()?;
            let mut verifier = CompareWriter::new(reader, address);
            self.read_to_writer(address, total as u32, raw, &mut verifier, |mut current| {
                current.operation = "Verify".into();
                current.message = "Verifying flash".into();
                progress(current);
            })?;
            return if !verifier.mismatch {
                Ok(())
            } else {
                Err(ProtocolError::DeviceStatus {
                    status: 14,
                    opcode: op::VERIFY,
                    detail: verifier.first_offset.unwrap_or(address),
                })
            };
        }
        let started = Instant::now();
        let mut completed = 0u64;
        let mut expected = vec![0u8; self.max_payload];
        while completed < total {
            self.check_abort()?;
            let chunk = ((total - completed) as usize).min(expected.len());
            reader.read_exact(&mut expected[..chunk]).map_err(|error| {
                ProtocolError::Transport(crate::transport::TransportError::Io(error))
            })?;
            let (actual, _) = self.protocol.transact(
                if raw { op::READ_RAW } else { op::READ },
                address,
                chunk as u32,
                &[],
            )?;
            if let Some(index) = actual
                .iter()
                .zip(expected[..chunk].iter())
                .position(|(a, e)| a != e)
            {
                return Err(ProtocolError::DeviceStatus {
                    status: 14,
                    opcode: op::VERIFY,
                    detail: address + index as u32,
                });
            }
            address += chunk as u32;
            completed += chunk as u64;
            emit_progress(
                &mut progress,
                "Verify",
                completed,
                total,
                started,
                "Verifying flash",
            );
        }
        Ok(())
    }

    pub fn blank_check(
        &mut self,
        mut address: u32,
        mut size: u32,
        raw: bool,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        if self.capabilities.capability_bits & CAP_FLASH_READ_STREAM != 0
            && size as usize > self.max_payload
        {
            let mut checker = BlankWriter {
                base: address,
                ..BlankWriter::default()
            };
            self.read_to_writer(address, size, raw, &mut checker, |mut current| {
                current.operation = "Blank check".into();
                current.message = "Checking erased flash".into();
                progress(current);
            })?;
            return if !checker.non_blank {
                Ok(())
            } else {
                Err(ProtocolError::NotBlank(match checker.first_offset {
                    Some(offset) => format!("flash is not blank (first non-0xFF at 0x{offset:X})"),
                    None => "flash is not blank".into(),
                }))
            };
        }
        let total = size as u64;
        let started = Instant::now();
        let range_start = address;
        while size > 0 {
            self.check_abort()?;
            let chunk = size.min(self.max_payload as u32);
            let (actual, _) = self.protocol.transact(
                if raw { op::READ_RAW } else { op::READ },
                address,
                chunk,
                &[],
            )?;
            if let Some(index) = actual.iter().position(|value| *value != 0xff) {
                return Err(ProtocolError::NotBlank(format!(
                    "flash is not blank (first non-0xFF at 0x{:X})",
                    address + index as u32
                )));
            }
            address += chunk;
            size -= chunk;
            emit_progress(
                &mut progress,
                "Blank check",
                (address - range_start) as u64,
                total,
                started,
                "Checking erased flash",
            );
        }
        Ok(())
    }

    pub fn scan_bad_blocks(&mut self) -> Result<Vec<u32>, ProtocolError> {
        self.check_abort()?;
        let (bitmap, block_count) = self.protocol.transact(op::SCAN_BAD_BLOCKS, 0, 0, &[])?;
        if bitmap.len() != (block_count as usize + 7) / 8 {
            return Err(ProtocolError::InvalidPayload);
        }
        let bad = (0..block_count)
            .filter(|block| bitmap[*block as usize / 8] & (1 << (*block % 8)) != 0)
            .collect();
        self.snapshot.bad_blocks = bad;
        Ok(self.snapshot.bad_blocks.clone())
    }

    pub fn usb_benchmark(
        &mut self,
        upload: bool,
        total: u32,
        verify: bool,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<Duration, ProtocolError> {
        if total == 0 || self.capabilities.capability_bits & CAP_USB_BENCHMARK == 0 {
            return Err(ProtocolError::InvalidPayload);
        }
        if self.capabilities.capability_bits & CAP_USB_STREAM_BENCHMARK != 0 {
            if !verify && self.capabilities.capability_bits & CAP_USB_STREAM_VERIFY_MODE == 0 {
                return Err(ProtocolError::InvalidPayload);
            }
            let started = Instant::now();
            let mut completed = 0u32;
            while completed < total {
                self.check_abort()?;
                let chunk = (total - completed).min(CANCELLABLE_STREAM_CHUNK);
                self.usb_stream_benchmark(
                    upload,
                    chunk,
                    verify,
                    &mut progress,
                    completed,
                    total,
                    started,
                )?;
                completed += chunk;
            }
            return Ok(started.elapsed());
        }

        let started = Instant::now();
        let mut completed = 0u32;
        let mut buffer = vec![0u8; self.max_payload];
        while completed < total {
            self.check_abort()?;
            let chunk = (total - completed).min(self.max_payload as u32) as usize;
            if upload {
                fill_benchmark_pattern(&mut buffer[..chunk], 0);
            }
            let (payload, accepted) = self.protocol.transact(
                op::USB_BENCHMARK,
                u32::from(upload),
                if upload { 0 } else { chunk as u32 },
                if upload { &buffer[..chunk] } else { &[] },
            )?;
            if accepted != chunk as u32 || (upload && !payload.is_empty()) {
                return Err(ProtocolError::InvalidPayload);
            }
            if !upload {
                if payload.len() != chunk {
                    return Err(ProtocolError::InvalidPayload);
                }
                if verify {
                    for (offset, value) in payload.iter().enumerate() {
                        if *value != benchmark_byte(offset as u32) {
                            return Err(ProtocolError::DeviceStatus {
                                status: 14,
                                opcode: op::USB_BENCHMARK,
                                detail: completed + offset as u32,
                            });
                        }
                    }
                }
            }
            completed += chunk as u32;
            emit_progress(
                &mut progress,
                "USB benchmark",
                completed as u64,
                total as u64,
                started,
                if upload { "USB OUT" } else { "USB IN" },
            );
        }
        Ok(started.elapsed())
    }

    fn usb_stream_benchmark(
        &mut self,
        upload: bool,
        total: u32,
        verify: bool,
        mut progress: impl FnMut(OperationProgress),
        progress_base: u32,
        progress_total: u32,
        started: Instant,
    ) -> Result<(), ProtocolError> {
        let mode = u32::from(upload) | (u32::from(!verify) << 8);
        let (payload, device_chunk) =
            self.protocol
                .transact(op::USB_STREAM_BEGIN, mode, total, &[])?;
        if !payload.is_empty() || device_chunk == 0 || device_chunk as usize > self.max_payload {
            return Err(ProtocolError::InvalidPayload);
        }
        // Dual OUT endpoints can keep both pipes full when the device does no
        // per-chunk work. Full device-side verify arms only one endpoint at a
        // time so the pattern check can overlap the next receive; matching
        // that with a single in-flight host chunk avoids completing both
        // buffers before either is checked.
        let batch_depth = if upload && verify { 1 } else { STREAM_BATCH_BUFFERS };
        let mut buffers = vec![vec![0u8; device_chunk as usize]; batch_depth];
        // The pattern repeats every BENCHMARK_PATTERN_PERIOD bytes. When the
        // device chunk is a whole number of periods every chunk starts on a
        // period boundary, so one fill covers the entire stream and the bus is
        // never left idle regenerating identical bytes between batches.
        let reusable = device_chunk as usize % BENCHMARK_PATTERN_PERIOD == 0;
        if upload && reusable {
            for buffer in &mut buffers {
                fill_benchmark_pattern(buffer, 0);
            }
        }
        let expected = (!upload && verify && reusable).then(|| {
            let mut expected = vec![0u8; device_chunk as usize];
            fill_benchmark_pattern(&mut expected, 0);
            expected
        });
        let mut completed = 0u32;
        while completed < total {
            self.check_abort()?;
            let batch_base = completed;
            let mut chunks = vec![0usize; batch_depth];
            let mut batch_size = 0usize;
            for (index, buffer) in buffers.iter_mut().enumerate() {
                let remaining = total - completed - batch_size as u32;
                if remaining == 0 {
                    break;
                }
                let chunk = remaining.min(device_chunk) as usize;
                if upload && !reusable {
                    fill_benchmark_pattern(&mut buffer[..chunk], batch_base + batch_size as u32);
                }
                chunks[index] = chunk;
                batch_size += chunk;
            }
            if upload {
                let write_buffers: Vec<&[u8]> = buffers
                    .iter()
                    .zip(chunks)
                    .filter_map(|(buffer, chunk)| (chunk != 0).then_some(&buffer[..chunk]))
                    .collect();
                self.protocol.stream_write_batch(&write_buffers)?;
            } else {
                let mut read_buffers: Vec<&mut [u8]> = buffers
                    .iter_mut()
                    .zip(chunks)
                    .filter_map(|(buffer, chunk)| (chunk != 0).then_some(&mut buffer[..chunk]))
                    .collect();
                self.protocol.stream_read_batch(&mut read_buffers)?;
                if verify {
                    let mut offset = 0u32;
                    for buffer in read_buffers {
                        let matched = match &expected {
                            Some(expected) => buffer == &expected[..buffer.len()],
                            None => buffer.iter().enumerate().all(|(index, value)| {
                                *value == benchmark_byte(batch_base + offset + index as u32)
                            }),
                        };
                        if !matched {
                            let index = buffer.iter().enumerate().find_map(|(index, value)| {
                                let expected_byte = match &expected {
                                    Some(expected) => expected[index],
                                    None => benchmark_byte(batch_base + offset + index as u32),
                                };
                                (*value != expected_byte).then_some(index as u32)
                            });
                            return Err(ProtocolError::DeviceStatus {
                                status: 14,
                                opcode: op::USB_STREAM_STATUS,
                                detail: batch_base + offset + index.unwrap_or(0),
                            });
                        }
                        offset += buffer.len() as u32;
                    }
                }
            }
            completed += batch_size as u32;
            emit_progress(
                &mut progress,
                "USB benchmark",
                (progress_base + completed) as u64,
                progress_total as u64,
                started,
                if upload { "USB OUT" } else { "USB IN" },
            );
        }
        let (status, reported) = self.protocol.transact(op::USB_STREAM_STATUS, 0, 0, &[])?;
        if !status.is_empty() || reported != total {
            return Err(ProtocolError::InvalidPayload);
        }
        Ok(())
    }

    pub fn release_flash(&mut self) -> Result<(), ProtocolError> {
        if !self.protocol.is_open() {
            return Ok(());
        }
        /* Always ask the device to drop its profile.  The host-side
         * flash_configured flag can be stale after reconnect, and the
         * firmware treats RELEASE_FLASH as idempotent. */
        let result = self
            .protocol
            .transact(op::RELEASE_FLASH, 0, 0, &[])
            .map(|_| ());
        if result.is_ok() {
            self.flash_configured = false;
        }
        result
    }

    pub fn abort(&mut self) -> Result<(), ProtocolError> {
        self.request_abort();
        self.protocol.transact(op::ABORT, 0, 0, &[]).map(|_| ())
    }

    pub fn firmware_update(
        &mut self,
        image: &[u8],
        requested_slot: Option<u32>,
        version: u32,
        mut progress: impl FnMut(OperationProgress),
    ) -> Result<(), ProtocolError> {
        // The public/automatic update path mirrors the original NANDO
        // workflow: one factory image contains both linked applications and
        // the host extracts the inactive one.  A raw slot image remains
        // available to internal callers by passing Some(0) or Some(1).
        if requested_slot.is_none() {
            let layout = firmware_layout(&self.snapshot.firmware_version);
            if image.len() != layout.factory_size {
                return Err(ProtocolError::InvalidFirmwareImage(format!(
                    "automatic firmware update requires the {} KiB factory image; got {} bytes",
                    layout.factory_size / 1024,
                    image.len()
                )));
            }
        }
        let (image, slot) = prepare_firmware_image(
            image,
            &self.snapshot.firmware_version,
            self.snapshot.active_slot,
            requested_slot,
        )?;
        let mut manifest = [0u8; 32];
        manifest[0..4].copy_from_slice(&0x3355_5746u32.to_le_bytes());
        manifest[4..8].copy_from_slice(&(image.len() as u32).to_le_bytes());
        manifest[8..12].copy_from_slice(&crc32(&image).to_le_bytes());
        manifest[12..16].copy_from_slice(&slot.to_le_bytes());
        manifest[16..20].copy_from_slice(&version.to_le_bytes());
        self.protocol.transact(op::FW_BEGIN, 0, 0, &manifest)?;
        let started = Instant::now();
        let mut offset = 0usize;
        while offset < image.len() {
            self.check_abort()?;
            let end = (offset + self.max_payload).min(image.len());
            let (_, accepted) =
                self.protocol
                    .transact(op::FW_DATA, offset as u32, 0, &image[offset..end])?;
            if accepted != end as u32 {
                return Err(ProtocolError::InvalidPayload);
            }
            offset = end;
            emit_progress(
                &mut progress,
                "Firmware update",
                offset as u64,
                image.len() as u64,
                started,
                "Updating programmer firmware",
            );
        }
        self.protocol.transact(op::FW_COMMIT, 0, 0, &[])?;
        /* Commit replies, then the MCU resets into the new image.  The WinUSB
         * handle is immediately stale — close it before any follow-up I/O. */
        self.force_disconnect();
        Ok(())
    }
}

fn flash_stream_options(raw: bool, requested_skip: bool, supported: bool) -> [u8; 4] {
    [u8::from(raw), u8::from(requested_skip && supported), 0, 0]
}

/// `benchmark_byte` multiplies by an odd constant modulo 256, so the pattern
/// repeats every 256 bytes.
const BENCHMARK_PATTERN_PERIOD: usize = 256;

fn benchmark_byte(offset: u32) -> u8 {
    offset.wrapping_mul(131).wrapping_add(0x5a) as u8
}

fn fill_benchmark_pattern(buffer: &mut [u8], start: u32) {
    for (offset, value) in buffer.iter_mut().enumerate() {
        *value = benchmark_byte(start.wrapping_add(offset as u32));
    }
}

struct CompareWriter<'a, R: Read> {
    expected: &'a mut R,
    buffer: Vec<u8>,
    base: u32,
    scanned: u32,
    mismatch: bool,
    first_offset: Option<u32>,
}

impl<'a, R: Read> CompareWriter<'a, R> {
    fn new(expected: &'a mut R, base: u32) -> Self {
        Self {
            expected,
            buffer: Vec::new(),
            base,
            scanned: 0,
            mismatch: false,
            first_offset: None,
        }
    }
}

impl<R: Read> Write for CompareWriter<'_, R> {
    fn write(&mut self, actual: &[u8]) -> std::io::Result<usize> {
        self.buffer.resize(actual.len(), 0);
        self.expected.read_exact(&mut self.buffer)?;
        if self.first_offset.is_none() {
            if let Some(index) = self
                .buffer
                .iter()
                .zip(actual.iter())
                .position(|(expected, got)| expected != got)
            {
                self.mismatch = true;
                self.first_offset = Some(self.base.saturating_add(self.scanned + index as u32));
            }
        } else if self.buffer != actual {
            self.mismatch = true;
        }
        self.scanned = self.scanned.saturating_add(actual.len() as u32);
        Ok(actual.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct BlankWriter {
    base: u32,
    non_blank: bool,
    scanned: u32,
    first_offset: Option<u32>,
}

impl Write for BlankWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.first_offset.is_none() {
            if let Some(index) = data.iter().position(|value| *value != 0xff) {
                self.non_blank = true;
                self.first_offset = Some(self.base.saturating_add(self.scanned + index as u32));
            }
        } else {
            self.non_blank = true;
        }
        self.scanned = self.scanned.saturating_add(data.len() as u32);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn emit_progress(
    callback: &mut impl FnMut(OperationProgress),
    operation: &str,
    completed: u64,
    total: u64,
    started: Instant,
    message: &str,
) {
    let elapsed = started.elapsed().max(Duration::from_millis(1));
    callback(OperationProgress {
        operation: operation.into(),
        completed,
        total,
        bytes_per_second: (completed as f64 / elapsed.as_secs_f64()) as u64,
        message: message.into(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_stream_sets_skip_blank_flag_only_when_supported() {
        assert_eq!(flash_stream_options(false, true, true), [0, 1, 0, 0]);
        assert_eq!(flash_stream_options(true, true, true), [1, 1, 0, 0]);
        assert_eq!(flash_stream_options(false, true, false), [0, 0, 0, 0]);
        assert_eq!(flash_stream_options(false, false, true), [0, 0, 0, 0]);
    }

    #[test]
    fn benchmark_pattern_matches_firmware_formula() {
        let mut data = [0u8; 4];
        fill_benchmark_pattern(&mut data, 0);
        assert_eq!(data, [0x5a, 0xdd, 0x60, 0xe3]);
    }

    fn test_application_image(base: usize) -> Vec<u8> {
        let mut image = vec![0xff; 116 * 1024];
        image[0..4].copy_from_slice(&0x2000_1000u32.to_le_bytes());
        image[4..8].copy_from_slice(&((base + 0x101) as u32).to_le_bytes());
        image
    }

    #[test]
    fn firmware_update_auto_selects_inactive_slot_for_an_app_image() {
        let image = test_application_image(0x0802_2000);
        let (prepared, slot) =
            prepare_firmware_image(&image, "6.4.0-at32-a", 0, None).expect("valid App B image");
        assert_eq!(slot, 1);
        assert_eq!(prepared.len(), 8);
    }

    #[test]
    fn firmware_update_rejects_an_image_linked_for_the_wrong_slot() {
        let image = test_application_image(0x0800_5000);
        let error = prepare_firmware_image(&image, "6.4.0-at32-a", 0, None)
            .expect_err("active-slot image must not be sent to slot B");
        assert!(error.to_string().contains("does not match slot B"));
    }

    #[test]
    fn firmware_update_extracts_the_requested_slot_from_factory_image() {
        let mut factory = vec![0xff; 256 * 1024];
        let app_a = test_application_image(0x0800_5000);
        let app_b = test_application_image(0x0802_2000);
        factory[0x5000..0x5000 + app_a.len()].copy_from_slice(&app_a);
        factory[0x22000..0x22000 + app_b.len()].copy_from_slice(&app_b);
        let (prepared, slot) =
            prepare_firmware_image(&factory, "6.4.0-at32-a", 0, None).expect("valid factory image");
        assert_eq!(slot, 1);
        assert_eq!(prepared.len(), 8);
    }

    #[test]
    fn firmware_update_rewrites_exclusive_sram_top_sp_for_at32() {
        let mut image = test_application_image(0x0802_2000);
        image[0..4].copy_from_slice(&0x2001_9800u32.to_le_bytes());
        let (prepared, slot) =
            prepare_firmware_image(&image, "6.4.3-at32-a", 0, None).expect("normalized image");
        assert_eq!(slot, 1);
        assert_eq!(
            u32::from_le_bytes(prepared[0..4].try_into().unwrap()),
            0x2001_97FC
        );
    }
}

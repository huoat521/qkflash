use crate::transport::{Transport, TransportError};
use serde::Serialize;
use thiserror::Error;

pub const MAGIC: u32 = 0x334F_444E;
pub const VERSION: u8 = 3;
pub const HEADER_SIZE: usize = 32;
pub const MAX_PAYLOAD: usize = 64 * 1024;

pub mod op {
    pub const GET_CAPS: u8 = 0x01;
    pub const GET_VERSION: u8 = 0x02;
    pub const SET_PROFILE: u8 = 0x10;
    pub const PROBE_ID: u8 = 0x11;
    pub const SCAN_BAD_BLOCKS: u8 = 0x12;
    pub const READ_SFDP: u8 = 0x13;
    pub const USB_BENCHMARK: u8 = 0x14;
    pub const USB_STREAM_BEGIN: u8 = 0x15;
    pub const USB_STREAM_STATUS: u8 = 0x16;
    pub const FLASH_READ_STREAM_BEGIN: u8 = 0x17;
    pub const FLASH_READ_STREAM_STATUS: u8 = 0x18;
    pub const FLASH_WRITE_STREAM_BEGIN: u8 = 0x19;
    pub const FLASH_WRITE_STREAM_STATUS: u8 = 0x1A;
    pub const READ: u8 = 0x20;
    pub const PROGRAM: u8 = 0x21;
    pub const ERASE: u8 = 0x22;
    pub const VERIFY: u8 = 0x23;
    pub const READ_RAW: u8 = 0x24;
    pub const PROGRAM_RAW: u8 = 0x25;
    pub const ABORT: u8 = 0x2F;
    pub const TARGET_ENABLE: u8 = 0x30;
    pub const GET_TARGET_STATE: u8 = 0x31;
    pub const RELEASE_FLASH: u8 = 0x32;
    pub const AUTO_PROBE_ID: u8 = 0x33;
    pub const AUTO_PROBE_MODE_SHIFT: u32 = 16;
    pub const REBOOT_BOOTLOADER: u8 = 0x40;
    pub const FW_BEGIN: u8 = 0x41;
    pub const FW_DATA: u8 = 0x42;
    pub const FW_COMMIT: u8 = 0x43;
}

pub mod flash_fault {
    pub const NONE: u32 = 0;
    pub const GENERIC: u32 = 1;
    pub const NOT_CONFIGURED: u32 = 2;
    pub const QSPI: u32 = 3;
    pub const TIMEOUT: u32 = 4;
    pub const PROFILE: u32 = 5;
    pub const RESET: u32 = 6;
    pub const FEATURE: u32 = 7;
    pub const PAGE_READ: u32 = 8;
    pub const DATA: u32 = 9;
    pub const PROGRAM: u32 = 10;
    pub const ERASE: u32 = 11;
    pub const PROBE: u32 = 12;
    pub const BUSY_WAIT: u32 = 13;
    pub const ABORT: u32 = 14;
    pub const BAD_BLOCK_SCAN: u32 = 15;
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Capabilities {
    pub capability_bits: u32,
    pub max_payload: u32,
    pub max_qspi_khz: u32,
    pub usb_packet_size: u16,
    pub protocol_version: u8,
    pub profile_version: u8,
    pub read_buffer_count: u8,
    pub write_buffer_count: u8,
}

impl Capabilities {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 32 {
            return None;
        }
        Some(Self {
            capability_bits: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            max_payload: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            max_qspi_khz: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            usb_packet_size: u16::from_le_bytes(bytes[12..14].try_into().unwrap()),
            protocol_version: bytes[14],
            profile_version: bytes[15],
            read_buffer_count: bytes[16],
            write_buffer_count: bytes[17],
        })
    }
}

pub fn opcode_name(opcode: u8) -> &'static str {
    match opcode {
        op::GET_CAPS => "get-caps",
        op::GET_VERSION => "get-version",
        op::SET_PROFILE => "set-profile",
        op::PROBE_ID => "probe-id",
        op::SCAN_BAD_BLOCKS => "scan-bad-blocks",
        op::READ_SFDP => "read-sfdp",
        op::USB_BENCHMARK => "usb-benchmark",
        op::USB_STREAM_BEGIN => "usb-stream-begin",
        op::USB_STREAM_STATUS => "usb-stream-status",
        op::FLASH_READ_STREAM_BEGIN => "flash-read-stream-begin",
        op::FLASH_READ_STREAM_STATUS => "flash-read-stream-status",
        op::FLASH_WRITE_STREAM_BEGIN => "flash-write-stream-begin",
        op::FLASH_WRITE_STREAM_STATUS => "flash-write-stream-status",
        op::READ => "read",
        op::PROGRAM => "program",
        op::ERASE => "erase",
        op::VERIFY => "verify",
        op::READ_RAW => "read-raw",
        op::PROGRAM_RAW => "program-raw",
        op::ABORT => "abort",
        op::TARGET_ENABLE => "target-enable",
        op::GET_TARGET_STATE => "get-target-state",
        op::RELEASE_FLASH => "release-flash",
        op::AUTO_PROBE_ID => "auto-probe-id",
        op::REBOOT_BOOTLOADER => "reboot-bootloader",
        op::FW_BEGIN => "fw-begin",
        op::FW_DATA => "fw-data",
        op::FW_COMMIT => "fw-commit",
        _ => "unknown-op",
    }
}

fn status_meaning(status: u32) -> &'static str {
    match status {
        6 => "unsupported operation",
        7 => "invalid argument",
        8 => "flash not configured",
        9 => "programmer busy",
        10 => "I/O error",
        11 => "timeout",
        12 => "cancelled",
        13 => "voltage mismatch",
        14 => "verify failed",
        15 => "not blank",
        _ => "device error",
    }
}

fn fault_meaning(detail: u32) -> Option<&'static str> {
    match detail {
        flash_fault::GENERIC => Some("unspecified flash engine failure"),
        flash_fault::NOT_CONFIGURED => Some("flash profile is not loaded"),
        flash_fault::QSPI => Some("QSPI transfer or clock setup failed"),
        flash_fault::TIMEOUT => Some("QSPI/hardware timeout"),
        flash_fault::PROFILE => Some("chip profile rejected (CRC/fields invalid)"),
        flash_fault::RESET => Some("NAND/NOR reset sequence failed"),
        flash_fault::FEATURE => {
            Some("feature/status register setup failed (lock, ECC-E, BUF, QE, …)")
        }
        flash_fault::PAGE_READ => Some("page-read command failed"),
        flash_fault::DATA => Some("cache/array data transfer failed"),
        flash_fault::PROGRAM => Some("program load/execute failed"),
        flash_fault::ERASE => Some("block erase failed"),
        flash_fault::PROBE => Some("JEDEC/ID probe transfer failed"),
        flash_fault::BUSY_WAIT => Some("timed out waiting for flash ready/BUSY"),
        flash_fault::ABORT => Some("operation aborted"),
        flash_fault::BAD_BLOCK_SCAN => Some("bad-block marker read failed"),
        _ => None,
    }
}

fn opcode_hint(opcode: u8) -> Option<&'static str> {
    match opcode {
        op::SET_PROFILE => Some(
            "loading the chip profile (QSPI init, reset, or ECC/BUF/lock feature setup)",
        ),
        op::PROBE_ID => Some("reading the JEDEC/device ID"),
        op::AUTO_PROBE_ID => Some("auto-probing JEDEC ID under the selected VIO"),
        op::READ | op::READ_RAW | op::FLASH_READ_STREAM_BEGIN | op::FLASH_READ_STREAM_STATUS => {
            Some("reading flash data")
        }
        op::PROGRAM
        | op::PROGRAM_RAW
        | op::FLASH_WRITE_STREAM_BEGIN
        | op::FLASH_WRITE_STREAM_STATUS => Some("programming flash data"),
        op::ERASE => Some("erasing flash"),
        op::VERIFY => Some("verifying programmed data"),
        op::SCAN_BAD_BLOCKS => Some("scanning NAND bad-block markers"),
        op::TARGET_ENABLE => Some("enabling or measuring target VIO"),
        op::USB_BENCHMARK | op::USB_STREAM_BEGIN | op::USB_STREAM_STATUS => {
            Some("USB benchmark transfer")
        }
        op::FW_BEGIN | op::FW_DATA | op::FW_COMMIT => Some(
            "updating programmer firmware (use the 256 KiB AT32 factory image; commit checks the vector table, CRC and boot metadata)",
        ),
        _ => None,
    }
}

fn firmware_fault_meaning(detail: u32) -> Option<&'static str> {
    match detail {
        flash_fault::GENERIC => Some(
            "programmer firmware commit rejected (invalid reset SP/vector, image CRC mismatch, or boot metadata write failed)",
        ),
        _ => None,
    }
}

/// Extra human text for non-IO statuses. Status 10 uses flash_fault codes in
/// `detail`; 13 uses measured millivolts; 14 uses a mismatch offset/address.
fn status_detail_meaning(status: u32, opcode: u8, detail: u32) -> Option<String> {
    match status {
        10 if matches!(opcode, op::FW_BEGIN | op::FW_DATA | op::FW_COMMIT) => {
            firmware_fault_meaning(detail)
                .or_else(|| fault_meaning(detail))
                .map(str::to_string)
                .or_else(|| opcode_hint(opcode).map(|hint| format!("while {hint}")))
        }
        10 => fault_meaning(detail).map(str::to_string).or_else(|| {
            opcode_hint(opcode).map(|hint| format!("while {hint}"))
        }),
        11 => Some("a protocol/hardware wait expired (not a flash BUSY timeout — those are status 10 detail=busy-wait)".into()),
        12 => Some("the device reported cancellation".into()),
        13 if detail != 0 => Some(format!("measured {detail} mV at the target")),
        13 => opcode_hint(opcode)
            .or(Some("target VIO out of range or not enabled"))
            .map(str::to_string),
        14 if detail != 0 => Some(format!("first mismatch at 0x{detail:X}")),
        14 => Some("data did not match the expected pattern".into()),
        15 if detail != 0 => Some(format!("first non-0xFF at 0x{detail:X}")),
        7 => opcode_hint(opcode).map(|hint| format!("bad argument while {hint}")),
        8 => Some("send set-profile before this flash operation".into()),
        9 => Some("wait for the in-flight stream/command to finish, or abort it".into()),
        _ => opcode_hint(opcode).map(|hint| format!("while {hint}")),
    }
}

pub fn format_device_error(status: u32, opcode: u8, detail: u32) -> String {
    let op = if opcode == 0 {
        "device".to_string()
    } else {
        opcode_name(opcode).to_string()
    };
    let mut parts = vec![format!("{op} failed: {}", status_meaning(status))];
    if let Some(extra) = status_detail_meaning(status, opcode, detail) {
        parts.push(extra);
    }
    if detail != 0 {
        parts.push(format!("[status={status} detail={detail} op=0x{opcode:02X}]"));
    } else if opcode != 0 {
        parts.push(format!("[status={status} op=0x{opcode:02X}]"));
    } else {
        parts.push(format!("[status={status}]"));
    }
    /* "a failed: b; c; [tags]" */
    let tags = parts.pop().unwrap();
    if parts.len() == 1 {
        format!("{} {}", parts[0], tags)
    } else {
        format!("{}; {} {}", parts[0], parts[1..].join("; "), tags)
    }
}

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("payload is larger than the protocol limit")]
    PayloadTooLarge,
    #[error("invalid protocol response header")]
    InvalidHeader,
    #[error("protocol response CRC mismatch")]
    CrcMismatch,
    #[error("{}", format_device_error(*status, *opcode, *detail))]
    DeviceStatus {
        status: u32,
        opcode: u8,
        detail: u32,
    },
    #[error("{0}")]
    NotBlank(String),
    #[error("JEDEC ID mismatch: expected {expected}, got {actual}")]
    JedecIdMismatch { expected: String, actual: String },
    #[error("JEDEC ID reads were not stable")]
    UnstableJedecId,
    #[error("unexpected response payload")]
    InvalidPayload,
    #[error("invalid firmware image: {0}")]
    InvalidFirmwareImage(String),
    #[error("operation was cancelled")]
    Cancelled,
}

impl ProtocolError {
    pub fn device_status_code(status: u32) -> Self {
        Self::DeviceStatus {
            status,
            opcode: 0,
            detail: 0,
        }
    }

    /// Stable machine-readable error identifier for CLI/UI integrations.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Transport(_) => "transport_error",
            Self::PayloadTooLarge => "payload_too_large",
            Self::InvalidHeader => "invalid_response_header",
            Self::CrcMismatch => "response_crc_mismatch",
            Self::DeviceStatus { status: 10, .. } => "device_io_error",
            Self::DeviceStatus { status: 13, .. } => "device_voltage_mismatch",
            Self::DeviceStatus { status: 14, .. } => "device_verify_failed",
            Self::DeviceStatus { status: 15, .. } => "device_not_blank",
            Self::DeviceStatus { .. } => "device_status",
            Self::NotBlank(_) => "not_blank",
            Self::JedecIdMismatch { .. } => "jedec_id_mismatch",
            Self::UnstableJedecId => "unstable_jedec_id",
            Self::InvalidPayload => "invalid_response_payload",
            Self::InvalidFirmwareImage(_) => "invalid_firmware_image",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn device_status(&self) -> Option<u32> {
        match self {
            Self::DeviceStatus { status, .. } => Some(*status),
            Self::NotBlank(_) => Some(15),
            _ => None,
        }
    }

    pub fn device_detail(&self) -> Option<u32> {
        match self {
            Self::DeviceStatus { detail, .. } if *detail != 0 => Some(*detail),
            _ => None,
        }
    }

    pub fn device_opcode(&self) -> Option<u8> {
        match self {
            Self::DeviceStatus { opcode, .. } if *opcode != 0 => Some(*opcode),
            _ => None,
        }
    }
}

pub fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 16] = [
        0x0000_0000,
        0x1db7_1064,
        0x3b6e_20c8,
        0x26d9_30ac,
        0x76dc_4190,
        0x6b6b_51f4,
        0x4db2_6158,
        0x5005_713c,
        0xedb8_8320,
        0xf00f_9344,
        0xd6d6_a3e8,
        0xcb61_b38c,
        0x9b64_c2b0,
        0x86d3_d2d4,
        0xa00a_e278,
        0xbdbd_f21c,
    ];
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= *byte as u32;
        crc = (crc >> 4) ^ TABLE[(crc & 0x0f) as usize];
        crc = (crc >> 4) ^ TABLE[(crc & 0x0f) as usize];
    }
    !crc
}

pub struct Protocol<T: Transport> {
    transport: T,
    sequence: u32,
}

impl<T: Transport> Protocol<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            sequence: 1,
        }
    }

    pub fn open(&mut self) -> Result<(), ProtocolError> {
        self.transport.open().map_err(Into::into)
    }
    pub fn close(&mut self) {
        self.transport.close();
    }
    pub fn is_open(&self) -> bool {
        self.transport.is_open()
    }

    pub fn transact(
        &mut self,
        opcode: u8,
        argument0: u32,
        argument1: u32,
        payload: &[u8],
    ) -> Result<(Vec<u8>, u32), ProtocolError> {
        if payload.len() > MAX_PAYLOAD {
            return Err(ProtocolError::PayloadTooLarge);
        }
        let sequence = self.sequence;
        self.sequence = self.sequence.wrapping_add(1);
        let mut header = [0u8; HEADER_SIZE];
        header[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        header[4] = VERSION;
        header[5] = HEADER_SIZE as u8;
        header[6] = opcode;
        header[8..12].copy_from_slice(&sequence.to_le_bytes());
        header[12..16].copy_from_slice(&argument0.to_le_bytes());
        header[16..20].copy_from_slice(&argument1.to_le_bytes());
        header[20..24].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        header[24..28].copy_from_slice(
            &if payload.is_empty() {
                0
            } else {
                crc32(payload)
            }
            .to_le_bytes(),
        );
        let checksum = crc32(&header[..28]);
        header[28..32].copy_from_slice(&checksum.to_le_bytes());
        /* The device arms one USB OUT DMA transfer for a complete protocol
         * frame.  A standalone 32-byte header is a short USB packet, so a
         * second WinUSB write for the payload cannot complete that receive.
         * Keep header and payload in one host transfer. */
        let mut request = Vec::with_capacity(HEADER_SIZE + payload.len());
        request.extend_from_slice(&header);
        request.extend_from_slice(payload);
        self.transport.write_all(&request)?;

        let mut response = [0u8; HEADER_SIZE];
        self.transport.read_exact(&mut response)?;
        let response_magic = u32::from_le_bytes(response[0..4].try_into().unwrap());
        let response_sequence = u32::from_le_bytes(response[8..12].try_into().unwrap());
        let response_status = u32::from_le_bytes(response[12..16].try_into().unwrap());
        let response_argument = u32::from_le_bytes(response[16..20].try_into().unwrap());
        let response_len = u32::from_le_bytes(response[20..24].try_into().unwrap()) as usize;
        let response_crc = u32::from_le_bytes(response[24..28].try_into().unwrap());
        let header_crc = u32::from_le_bytes(response[28..32].try_into().unwrap());
        if response_magic != MAGIC
            || response[4] != VERSION
            || response[5] as usize != HEADER_SIZE
            || response[6] != opcode
            || response[7] & 1 == 0
            || response_sequence != sequence
            || response_len > MAX_PAYLOAD
            || crc32(&response[..28]) != header_crc
        {
            return Err(ProtocolError::InvalidHeader);
        }
        let mut result = vec![0u8; response_len];
        if response_len > 0 {
            self.transport.read_exact(&mut result)?;
            if crc32(&result) != response_crc {
                return Err(ProtocolError::CrcMismatch);
            }
        }
        if response_status != 0 {
            return Err(ProtocolError::DeviceStatus {
                status: response_status,
                opcode,
                detail: response_argument,
            });
        }
        Ok((result, response_argument))
    }

    pub fn stream_read_exact(&mut self, data: &mut [u8]) -> Result<(), ProtocolError> {
        self.transport.read_exact(data).map_err(Into::into)
    }

    pub fn stream_write_all(&mut self, data: &[u8]) -> Result<(), ProtocolError> {
        self.transport.write_all(data).map_err(Into::into)
    }

    pub fn stream_read_batch(&mut self, buffers: &mut [&mut [u8]]) -> Result<(), ProtocolError> {
        self.transport.read_batch(buffers).map_err(Into::into)
    }

    pub fn stream_write_batch(&mut self, buffers: &[&[u8]]) -> Result<(), ProtocolError> {
        self.transport.write_batch(buffers).map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockTransport {
        writes: Vec<Vec<u8>>,
        response: Vec<u8>,
        read_offset: usize,
    }

    impl Transport for MockTransport {
        fn open(&mut self) -> Result<(), TransportError> {
            Ok(())
        }
        fn close(&mut self) {}
        fn is_open(&self) -> bool {
            true
        }
        fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
            self.writes.push(data.to_vec());
            Ok(())
        }
        fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), TransportError> {
            let end = self.read_offset + buf.len();
            if end > self.response.len() {
                return Err(TransportError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "short",
                )));
            }
            buf.copy_from_slice(&self.response[self.read_offset..end]);
            self.read_offset = end;
            Ok(())
        }
        fn read_batch(&mut self, buffers: &mut [&mut [u8]]) -> Result<(), TransportError> {
            for buf in buffers {
                self.read_exact(buf)?;
            }
            Ok(())
        }
        fn write_batch(&mut self, buffers: &[&[u8]]) -> Result<(), TransportError> {
            for buf in buffers {
                self.write_all(buf)?;
            }
            Ok(())
        }
    }

    fn empty_response(opcode: u8, sequence: u32) -> Vec<u8> {
        let mut response = [0u8; HEADER_SIZE];
        response[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        response[4] = VERSION;
        response[5] = HEADER_SIZE as u8;
        response[6] = opcode;
        response[7] = 1;
        response[8..12].copy_from_slice(&sequence.to_le_bytes());
        let checksum = crc32(&response[..28]);
        response[28..32].copy_from_slice(&checksum.to_le_bytes());
        response.to_vec()
    }

    #[test]
    fn request_header_and_payload_use_one_transport_write() {
        let transport = MockTransport {
            writes: Vec::new(),
            response: empty_response(op::SET_PROFILE, 1),
            read_offset: 0,
        };
        let mut protocol = Protocol::new(transport);
        protocol
            .transact(op::SET_PROFILE, 0, 0, &[0x11, 0x22, 0x33, 0x44])
            .unwrap();
        assert_eq!(protocol.transport.writes.len(), 1);
        assert_eq!(protocol.transport.writes[0].len(), HEADER_SIZE + 4);
        assert_eq!(
            &protocol.transport.writes[0][HEADER_SIZE..],
            &[0x11, 0x22, 0x33, 0x44]
        );
    }

    #[test]
    fn protocol_errors_expose_stable_machine_codes() {
        assert_eq!(ProtocolError::Cancelled.code(), "cancelled");
        assert_eq!(
            ProtocolError::device_status_code(14).code(),
            "device_verify_failed"
        );
        assert_eq!(
            ProtocolError::device_status_code(14).device_status(),
            Some(14)
        );
    }

    #[test]
    fn device_status_message_includes_opcode_and_fault() {
        let message = format_device_error(10, op::SET_PROFILE, flash_fault::FEATURE);
        assert!(message.contains("set-profile"));
        assert!(message.contains("feature"));
        assert!(message.contains("status=10"));
        assert!(message.contains("detail=7"));
    }

    #[test]
    fn voltage_and_verify_statuses_include_concrete_detail() {
        let voltage = format_device_error(13, op::TARGET_ENABLE, 1720);
        assert!(voltage.contains("1720 mV"));
        assert!(voltage.contains("status=13"));

        let verify = format_device_error(14, op::VERIFY, 0x400);
        assert!(verify.contains("0x400"));
        assert!(verify.contains("status=14"));
    }
}

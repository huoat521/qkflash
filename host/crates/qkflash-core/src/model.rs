use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlashKind {
    Nor,
    Nand,
}

impl FlashKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Nor => "SPI NOR",
            Self::Nand => "SPI NAND",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FlashOperations {
    #[serde(default)]
    pub read: Value,
    #[serde(default)]
    pub program: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChipDefinition {
    pub name: String,
    #[serde(default)]
    pub manufacturer: String,
    pub kind: FlashKind,
    #[serde(default)]
    pub voltage_mv: u32,
    #[serde(default)]
    pub id: Vec<u8>,
    #[serde(default)]
    pub id_method: String,
    #[serde(default)]
    pub page_size: u32,
    #[serde(default)]
    pub oob_size: u32,
    #[serde(default)]
    pub block_size: u32,
    #[serde(default)]
    pub total_size: u64,
    #[serde(default)]
    pub bbm_offset: u8,
    #[serde(default)]
    pub programmable: bool,
    #[serde(default)]
    pub support_reason: String,
    #[serde(default)]
    pub source_status: String,
    #[serde(default)]
    pub operation_support: String,
    #[serde(default)]
    pub profile_hex: String,
    #[serde(default)]
    pub f723_ops: FlashOperations,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ChipDefinition {
    pub fn jedec_hex(&self) -> String {
        self.id
            .iter()
            .map(|v| format!("{v:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn capacity_label(&self) -> String {
        const MIB: u64 = 1024 * 1024;
        if self.total_size >= MIB && self.total_size % MIB == 0 {
            format!("{} MiB", self.total_size / MIB)
        } else {
            format!("{} bytes", self.total_size)
        }
    }

    pub fn voltage_label(&self) -> String {
        match self.voltage_mv {
            1700..=2000 => "1.8 V".into(),
            2700..=3600 => "3.3 V".into(),
            0 => "Unknown".into(),
            value => format!("{:.2} V", value as f32 / 1000.0),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChipSummary {
    pub name: String,
    pub manufacturer: String,
    pub kind: FlashKind,
    pub kind_label: String,
    pub voltage_mv: u32,
    pub voltage_label: String,
    pub jedec_id: String,
    pub total_size: u64,
    pub capacity_label: String,
    pub page_size: u32,
    pub oob_size: u32,
    pub block_size: u32,
    pub programmable: bool,
    pub support_reason: String,
    pub operation_support: String,
}

impl From<&ChipDefinition> for ChipSummary {
    fn from(chip: &ChipDefinition) -> Self {
        Self {
            name: chip.name.clone(),
            manufacturer: chip.manufacturer.clone(),
            kind: chip.kind,
            kind_label: chip.kind.label().into(),
            voltage_mv: chip.voltage_mv,
            voltage_label: chip.voltage_label(),
            jedec_id: chip.jedec_hex(),
            total_size: chip.total_size,
            capacity_label: chip.capacity_label(),
            page_size: chip.page_size,
            oob_size: chip.oob_size,
            block_size: chip.block_size,
            programmable: chip.programmable,
            support_reason: chip.support_reason.clone(),
            operation_support: chip.operation_support.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeviceSnapshot {
    pub connected: bool,
    pub transport: String,
    pub firmware_version: String,
    pub active_slot: u32,
    pub selected_chip: Option<ChipSummary>,
    pub target_enabled: bool,
    pub selected_voltage_mv: u32,
    pub measured_voltage_mv: u32,
    pub current_clock_khz: u32,
    pub read_width: u8,
    pub program_width: u8,
    pub nand_ecc_enabled: Option<bool>,
    pub bad_blocks: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OperationProgress {
    pub operation: String,
    pub completed: u64,
    pub total: u64,
    pub bytes_per_second: u64,
    pub message: String,
}

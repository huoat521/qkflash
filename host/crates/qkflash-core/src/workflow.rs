use crate::{ChipDefinition, FlashKind};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PipelineOperation {
    Read,
    Program,
    Verify,
    Erase,
    #[serde(rename = "blank-check")]
    BlankCheck,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelinePartition {
    pub name: String,
    pub start: u64,
    pub length: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineOptions {
    #[serde(default = "default_true")]
    pub adaptive: bool,
    #[serde(default = "default_max_clock")]
    pub maximum_clock_khz: u32,
    #[serde(default = "default_width")]
    pub preferred_width: u8,
    #[serde(default = "default_stability_reads")]
    pub stability_reads: u8,
    #[serde(default = "default_true")]
    pub require_id_match: bool,
    #[serde(default = "default_voltage_tolerance")]
    pub voltage_tolerance_mv: u32,
    #[serde(default = "default_true")]
    pub erase_before_program: bool,
    /// When programming (or erasing), wipe the entire chip instead of only
    /// the block-aligned destination range for the selected image.
    #[serde(default = "default_true")]
    pub erase_whole_chip: bool,
    #[serde(default = "default_true")]
    pub blank_check_after_erase: bool,
    #[serde(default = "default_true")]
    pub verify_after_program: bool,
    #[serde(default = "default_true")]
    pub skip_blank_pages: bool,
    /// Internal NAND ECC policy; enabled by default and ignored for NOR.
    #[serde(default = "default_true")]
    pub internal_ecc: bool,
    #[serde(default)]
    pub raw: bool,
    #[serde(default = "default_bad_block_policy")]
    pub bad_block_policy: String,
    #[serde(default = "default_true")]
    pub release_on_complete: bool,
}

impl Default for PipelineOptions {
    fn default() -> Self {
        Self {
            adaptive: true,
            maximum_clock_khz: default_max_clock(),
            preferred_width: default_width(),
            stability_reads: default_stability_reads(),
            require_id_match: true,
            voltage_tolerance_mv: default_voltage_tolerance(),
            erase_before_program: true,
            erase_whole_chip: true,
            blank_check_after_erase: false,
            verify_after_program: true,
            skip_blank_pages: true,
            internal_ecc: true,
            raw: false,
            bad_block_policy: default_bad_block_policy(),
            release_on_complete: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRequest {
    pub operation: PipelineOperation,
    pub chip_model: String,
    pub address: u64,
    #[serde(default)]
    pub length: u64,
    pub input_path: Option<PathBuf>,
    #[serde(default)]
    pub input_offset: u64,
    pub output_path: Option<PathBuf>,
    #[serde(default)]
    pub partitions: Vec<PipelinePartition>,
    #[serde(default)]
    pub options: PipelineOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStageSpec {
    pub id: String,
    pub label: String,
    pub destructive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationPlan {
    pub valid: bool,
    pub operation: PipelineOperation,
    pub address: u64,
    pub effective_length: u64,
    pub end_address: u64,
    pub erase_address: u64,
    pub erase_length: u64,
    pub stages: Vec<PipelineStageSpec>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Error)]
pub enum PlanError {
    #[error("the selected chip is identification-only")]
    IdentificationOnly,
    #[error("an input image is required")]
    MissingInput,
    #[error("an output image path is required")]
    MissingOutput,
    #[error("the requested input range exceeds the image file")]
    InputRange,
    #[error("operation length must be greater than zero")]
    EmptyRange,
    #[error("operation range exceeds flash capacity")]
    FlashRange,
    #[error("address or length exceeds the protocol address range")]
    ProtocolRange,
    #[error("raw NAND operations must be aligned to a main+OOB page")]
    RawAlignment,
    #[error("bad-block policy must be stop, skip-globally or partition-skip")]
    BadBlockPolicy,
    #[error("partition-skip requires a partition containing the complete operation range")]
    MissingPartition,
    #[error("bad-block skipping requires a block-aligned start address")]
    SkipAlignment,
}

/// Address-space capacity for the requested transfer mode.
/// Raw NAND includes per-page OOB, so the linear range is larger than `total_size`.
pub fn address_capacity(chip: &ChipDefinition, raw: bool) -> u64 {
    if chip.kind == FlashKind::Nand && raw && chip.page_size > 0 && chip.oob_size > 0 {
        let pages = chip.total_size / chip.page_size as u64;
        pages * (chip.page_size as u64 + chip.oob_size as u64)
    } else {
        chip.total_size
    }
}

pub fn build_operation_plan(
    request: &PipelineRequest,
    chip: &ChipDefinition,
    input_file_size: Option<u64>,
) -> Result<OperationPlan, PlanError> {
    if !chip.programmable {
        return Err(PlanError::IdentificationOnly);
    }
    if !matches!(
        request.options.bad_block_policy.as_str(),
        "stop" | "skip-globally" | "partition-skip"
    ) {
        return Err(PlanError::BadBlockPolicy);
    }

    let capacity = address_capacity(chip, request.options.raw);
    let effective_length = match request.operation {
        PipelineOperation::Program | PipelineOperation::Verify => {
            if request.input_path.is_none() {
                return Err(PlanError::MissingInput);
            }
            let file_size = input_file_size.ok_or(PlanError::MissingInput)?;
            if request.input_offset > file_size {
                return Err(PlanError::InputRange);
            }
            let available = file_size - request.input_offset;
            let wanted = if request.length == 0 {
                available
            } else {
                request.length
            };
            if wanted == 0 || wanted > available {
                return Err(PlanError::InputRange);
            }
            wanted
        }
        PipelineOperation::Read => {
            /* output_path is optional: the UI reads into a scratch buffer and
             * only asks for a file when the user later saves. */
            request.length
        }
        PipelineOperation::Erase | PipelineOperation::BlankCheck => request.length,
    };
    if effective_length == 0 {
        return Err(PlanError::EmptyRange);
    }
    let end_address = request
        .address
        .checked_add(effective_length)
        .ok_or(PlanError::FlashRange)?;
    if end_address > capacity {
        return Err(PlanError::FlashRange);
    }
    if request.address > u32::MAX as u64 || effective_length > u32::MAX as u64 {
        return Err(PlanError::ProtocolRange);
    }
    if chip.kind == FlashKind::Nand && request.options.raw {
        let raw_page = chip.page_size as u64 + chip.oob_size as u64;
        if raw_page == 0 || request.address % raw_page != 0 || effective_length % raw_page != 0 {
            return Err(PlanError::RawAlignment);
        }
    }
    if chip.kind == FlashKind::Nand
        && request.options.bad_block_policy != "stop"
        && (request.address % chip.block_size.max(1) as u64 != 0 || request.options.raw)
    {
        return Err(PlanError::SkipAlignment);
    }
    if chip.kind == FlashKind::Nand && request.options.bad_block_policy == "partition-skip" {
        let contained = request.partitions.iter().any(|partition| {
            request.address >= partition.start
                && end_address <= partition.start.saturating_add(partition.length)
        });
        if !contained {
            return Err(PlanError::MissingPartition);
        }
    }

    let block = chip.block_size.max(1) as u64;
    /* Full-chip erase only applies to program-before-write.  Standalone Erase
     * already follows the dialog address range / "whole chip" checkbox. */
    let erase_whole_chip = matches!(request.operation, PipelineOperation::Program)
        && request.options.erase_before_program
        && request.options.erase_whole_chip;
    let (erase_address, erase_length, erase_end) = if erase_whole_chip {
        (0u64, chip.total_size, chip.total_size)
    } else {
        let erase_address = request.address / block * block;
        let erase_end = end_address.saturating_add(block - 1) / block * block;
        (
            erase_address,
            erase_end.saturating_sub(erase_address),
            erase_end,
        )
    };
    let mut warnings = Vec::new();
    if erase_whole_chip && effective_length < chip.total_size {
        warnings.push(format!(
            "Full-chip erase selected: 0x00000000..0x{erase_end:08X} (image uses 0x{:08X}..0x{end_address:08X})",
            request.address
        ));
    } else if !erase_whole_chip
        && (erase_address != request.address || erase_end != end_address)
    {
        warnings.push(format!(
            "Erase range is expanded to block boundaries: 0x{erase_address:08X}..0x{erase_end:08X}"
        ));
    }

    let erase_stage_label = if erase_whole_chip {
        "Erase entire chip"
    } else {
        "Erase destination blocks"
    };

    let mut stages = vec![stage("preflight", "Preflight safety checks", false)];
    if chip.kind == FlashKind::Nand {
        stages.push(stage("bad-block-scan", "Scan NAND bad blocks", false));
    }
    match request.operation {
        PipelineOperation::Read => stages.push(stage("read", "Read flash into buffer", false)),
        PipelineOperation::Program => {
            if request.options.erase_before_program {
                stages.push(stage("erase", erase_stage_label, true));
                if request.options.blank_check_after_erase {
                    stages.push(stage("blank-check", "Blank-check erased blocks", false));
                }
            }
            stages.push(stage("program", "Program image", true));
            if request.options.verify_after_program {
                stages.push(stage("verify", "Verify programmed data", false));
            }
        }
        PipelineOperation::Verify => stages.push(stage("verify", "Verify image", false)),
        PipelineOperation::Erase => {
            stages.push(stage("erase", erase_stage_label, true));
            if request.options.blank_check_after_erase {
                stages.push(stage("blank-check", "Blank-check erased blocks", false));
            }
        }
        PipelineOperation::BlankCheck => {
            stages.push(stage("blank-check", "Blank-check selected range", false))
        }
    }
    stages.push(stage(
        "finalize",
        "Release target and finalize report",
        false,
    ));
    Ok(OperationPlan {
        valid: true,
        operation: request.operation,
        address: request.address,
        effective_length,
        end_address,
        erase_address,
        erase_length,
        stages,
        warnings,
    })
}

fn stage(id: &str, label: &str, destructive: bool) -> PipelineStageSpec {
    PipelineStageSpec {
        id: id.into(),
        label: label.into(),
        destructive,
    }
}

fn default_true() -> bool {
    true
}
fn default_max_clock() -> u32 {
    72_000
}
fn default_width() -> u8 {
    4
}
fn default_stability_reads() -> u8 {
    3
}
fn default_voltage_tolerance() -> u32 {
    250
}
fn default_bad_block_policy() -> String {
    "stop".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChipDatabase, FlashKind};

    fn chip(kind: FlashKind) -> ChipDefinition {
        ChipDatabase::embedded()
            .unwrap()
            .all()
            .iter()
            .find(|chip| chip.kind == kind && chip.programmable)
            .unwrap()
            .clone()
    }

    #[test]
    fn program_plan_contains_complete_pipeline() {
        let chip = chip(FlashKind::Nor);
        let request = PipelineRequest {
            operation: PipelineOperation::Program,
            chip_model: chip.name.clone(),
            address: 0x1234,
            length: 4096,
            input_path: Some("image.bin".into()),
            input_offset: 0,
            output_path: None,
            partitions: vec![],
            options: PipelineOptions::default(),
        };
        let plan = build_operation_plan(&request, &chip, Some(8192)).unwrap();
        assert_eq!(
            plan.stages
                .iter()
                .map(|stage| stage.id.as_str())
                .collect::<Vec<_>>(),
            vec!["preflight", "erase", "program", "verify", "finalize"]
        );
        assert_eq!(plan.effective_length, 4096);
        assert_eq!(plan.erase_address, 0);
        assert_eq!(plan.erase_length, chip.total_size);
        assert!(
            plan.stages
                .iter()
                .any(|stage| stage.label == "Erase entire chip")
        );
    }

    #[test]
    fn program_plan_can_erase_only_destination_blocks() {
        let chip = chip(FlashKind::Nor);
        let mut options = PipelineOptions::default();
        options.erase_whole_chip = false;
        let request = PipelineRequest {
            operation: PipelineOperation::Program,
            chip_model: chip.name.clone(),
            address: 0x1234,
            length: 4096,
            input_path: Some("image.bin".into()),
            input_offset: 0,
            output_path: None,
            partitions: vec![],
            options,
        };
        let plan = build_operation_plan(&request, &chip, Some(8192)).unwrap();
        assert!(plan.erase_address <= request.address);
        assert!(plan.erase_length < chip.total_size);
        assert!(
            plan.stages
                .iter()
                .any(|stage| stage.label == "Erase destination blocks")
        );
    }

    #[test]
    fn nand_partition_skip_requires_containing_partition() {
        let chip = chip(FlashKind::Nand);
        let mut options = PipelineOptions::default();
        options.bad_block_policy = "partition-skip".into();
        let request = PipelineRequest {
            operation: PipelineOperation::Program,
            chip_model: chip.name.clone(),
            address: 0,
            length: 4096,
            input_path: Some("image.bin".into()),
            input_offset: 0,
            output_path: None,
            partitions: vec![],
            options,
        };
        assert!(matches!(
            build_operation_plan(&request, &chip, Some(4096)),
            Err(PlanError::MissingPartition)
        ));
    }

    #[test]
    fn raw_nand_whole_chip_read_uses_extended_capacity() {
        let chip = chip(FlashKind::Nand);
        assert!(chip.oob_size > 0);
        let raw_capacity = address_capacity(&chip, true);
        assert!(raw_capacity > chip.total_size);
        let mut options = PipelineOptions::default();
        options.raw = true;
        let request = PipelineRequest {
            operation: PipelineOperation::Read,
            chip_model: chip.name.clone(),
            address: 0,
            length: raw_capacity,
            input_path: None,
            input_offset: 0,
            output_path: None,
            partitions: vec![],
            options,
        };
        let plan = build_operation_plan(&request, &chip, None).unwrap();
        assert_eq!(plan.effective_length, raw_capacity);
        assert_eq!(plan.end_address, raw_capacity);
    }
}

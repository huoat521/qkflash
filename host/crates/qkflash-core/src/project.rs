use crate::{ChipDatabase, FlashKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectChip {
    pub model: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub voltage: String,
    #[serde(default = "default_true")]
    pub require_id_match: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusPolicy {
    #[serde(default = "default_true")]
    pub adaptive: bool,
    #[serde(default = "default_max_frequency")]
    pub max_frequency_khz: u32,
    #[serde(default = "default_min_frequency")]
    pub min_frequency_khz: u32,
    #[serde(default = "default_width")]
    pub preferred_width: u8,
    #[serde(default)]
    pub spi_mode: u8,
    #[serde(default = "default_stability_reads")]
    pub stability_reads: u8,
}

impl Default for BusPolicy {
    fn default() -> Self {
        Self {
            adaptive: true,
            max_frequency_khz: 72_000,
            min_frequency_khz: 1_000,
            preferred_width: 4,
            spi_mode: 0,
            stability_reads: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInput {
    pub file: PathBuf,
    #[serde(default)]
    pub file_offset: u64,
    #[serde(default)]
    pub flash_offset: u64,
    #[serde(default)]
    pub length: u64,
    #[serde(default = "default_fill")]
    pub fill: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partition {
    pub name: String,
    pub start_block: u32,
    pub last_block: u32,
    pub used_blocks: u32,
    #[serde(default)]
    pub image_offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NandPolicy {
    #[serde(default = "default_layout")]
    pub data_layout: String,
    #[serde(default = "default_bad_block_policy")]
    pub bad_block_policy: String,
    #[serde(default = "default_true")]
    pub internal_ecc: bool,
    #[serde(default = "default_true")]
    pub skip_blank_pages: bool,
    #[serde(default)]
    pub compare_oob: bool,
    #[serde(default = "default_verify_frame")]
    pub verify_frame_bytes: u32,
    #[serde(default)]
    pub max_bit_errors: u32,
    #[serde(default)]
    pub partitions: Vec<Partition>,
}

impl Default for NandPolicy {
    fn default() -> Self {
        Self {
            data_layout: default_layout(),
            bad_block_policy: default_bad_block_policy(),
            internal_ecc: true,
            skip_blank_pages: true,
            compare_oob: false,
            verify_frame_bytes: 512,
            max_bit_errors: 0,
            partitions: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRecipe {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub chip: ProjectChip,
    #[serde(default)]
    pub bus: BusPolicy,
    #[serde(default)]
    pub inputs: Vec<ProjectInput>,
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub nand: NandPolicy,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub warnings: Vec<String>,
    pub image_end: u64,
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("project JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("project file could not be read: {0}")]
    Io(#[from] std::io::Error),
    #[error("project validation failed: {0}")]
    Validation(String),
}

impl ProjectRecipe {
    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let mut recipe: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        if let Some(base) = path.parent() {
            for input in &mut recipe.inputs {
                if input.file.is_relative() {
                    input.file = base.join(&input.file);
                }
            }
        }
        Ok(recipe)
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn validate(&self, db: &ChipDatabase) -> Result<ValidationReport, ProjectError> {
        if self.schema != 1 {
            return Err(ProjectError::Validation(
                "unsupported project schema".into(),
            ));
        }
        let chip = db.by_name(&self.chip.model).ok_or_else(|| {
            ProjectError::Validation("chip model is not in the SPI database".into())
        })?;
        if !chip.programmable {
            return Err(ProjectError::Validation(
                "selected chip is identification-only".into(),
            ));
        }
        if !matches!(self.chip.kind.as_str(), "spi-nor" | "spi-nand") {
            return Err(ProjectError::Validation(
                "only SPI NOR and SPI NAND projects are supported".into(),
            ));
        }
        let expected_kind = match chip.kind {
            FlashKind::Nor => "spi-nor",
            FlashKind::Nand => "spi-nand",
        };
        if self.chip.kind != expected_kind {
            return Err(ProjectError::Validation(format!(
                "project chip type {} does not match database type {}",
                self.chip.kind, expected_kind
            )));
        }
        if self.bus.max_frequency_khz == 0
            || self.bus.min_frequency_khz == 0
            || self.bus.min_frequency_khz > self.bus.max_frequency_khz
        {
            return Err(ProjectError::Validation(
                "SPI frequency range is invalid".into(),
            ));
        }
        if self.bus.spi_mode > 3 {
            return Err(ProjectError::Validation(
                "SPI mode must be between 0 and 3".into(),
            ));
        }
        if self.bus.stability_reads == 0 {
            return Err(ProjectError::Validation(
                "SPI stability read count must be non-zero".into(),
            ));
        }
        if self.bus.preferred_width != 1
            && self.bus.preferred_width != 2
            && self.bus.preferred_width != 4
        {
            return Err(ProjectError::Validation(
                "preferred bus width must be 1, 2 or 4".into(),
            ));
        }
        if self.inputs.is_empty() {
            return Err(ProjectError::Validation(
                "project has no input images".into(),
            ));
        }
        const SUPPORTED_ACTIONS: &[&str] = &[
            "preflight",
            "erase",
            "erase-chip",
            "erase-if-required",
            "blank-check",
            "program",
            "verify",
        ];
        for action in &self.actions {
            if !SUPPORTED_ACTIONS.contains(&action.as_str()) {
                return Err(ProjectError::Validation(format!(
                    "unsupported project action: {action}"
                )));
            }
        }
        if self.actions.is_empty() {
            return Err(ProjectError::Validation(
                "project has no programming actions".into(),
            ));
        }
        let mut image_end = 0u64;
        for input in &self.inputs {
            let metadata = std::fs::metadata(&input.file)?;
            let available = metadata.len().saturating_sub(input.file_offset);
            let length = if input.length == 0 {
                available
            } else {
                input.length
            };
            if length > available {
                return Err(ProjectError::Validation(format!(
                    "input {} exceeds file length",
                    input.file.display()
                )));
            }
            image_end = image_end.max(input.flash_offset.saturating_add(length));
        }
        if image_end > chip.total_size {
            return Err(ProjectError::Validation(
                "project image exceeds flash capacity".into(),
            ));
        }
        if chip.kind == FlashKind::Nor
            && (!self.nand.partitions.is_empty() || self.nand.data_layout != "main")
        {
            return Err(ProjectError::Validation(
                "NAND policies cannot be applied to SPI NOR".into(),
            ));
        }
        if !matches!(self.nand.data_layout.as_str(), "main" | "main+oob") {
            return Err(ProjectError::Validation(
                "NAND data layout must be main or main+oob".into(),
            ));
        }
        if !matches!(
            self.nand.bad_block_policy.as_str(),
            "stop" | "skip" | "skip-globally" | "partition-skip"
        ) {
            return Err(ProjectError::Validation(
                "unsupported NAND bad-block policy".into(),
            ));
        }
        if self.nand.verify_frame_bytes == 0 {
            return Err(ProjectError::Validation(
                "NAND verify frame size must be non-zero".into(),
            ));
        }
        if self.nand.data_layout == "main+oob" && self.nand.internal_ecc && self.nand.compare_oob {
            return Err(ProjectError::Validation(
                "OOB comparison is unsafe while internal ECC is enabled".into(),
            ));
        }
        if self.nand.bad_block_policy == "partition-skip" && self.nand.partitions.is_empty() {
            return Err(ProjectError::Validation(
                "partition-skip requires at least one NAND partition".into(),
            ));
        }
        let mut partitions = self.nand.partitions.clone();
        partitions.sort_by_key(|partition| partition.start_block);
        for partition in &partitions {
            let available = partition
                .last_block
                .saturating_sub(partition.start_block)
                .saturating_add(1);
            if partition.start_block > partition.last_block
                || (self.nand.bad_block_policy == "partition-skip"
                    && (partition.used_blocks == 0 || partition.used_blocks > available))
            {
                return Err(ProjectError::Validation(format!(
                    "NAND partition {} has invalid block geometry",
                    partition.name
                )));
            }
        }
        for pair in partitions.windows(2) {
            if pair[0].last_block >= pair[1].start_block {
                return Err(ProjectError::Validation("NAND partitions overlap".into()));
            }
        }
        Ok(ValidationReport {
            valid: true,
            warnings: vec![],
            image_end,
        })
    }
}

fn default_true() -> bool {
    true
}
fn default_schema() -> u32 {
    1
}
fn default_max_frequency() -> u32 {
    72_000
}
fn default_min_frequency() -> u32 {
    1_000
}
fn default_width() -> u8 {
    4
}
fn default_stability_reads() -> u8 {
    3
}
fn default_fill() -> u8 {
    0xff
}
fn default_layout() -> String {
    "main".into()
}
fn default_bad_block_policy() -> String {
    "skip".into()
}
fn default_verify_frame() -> u32 {
    512
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_recipe(image: PathBuf) -> ProjectRecipe {
        ProjectRecipe {
            schema: 1,
            chip: ProjectChip {
                model: "W25N01GV".into(),
                kind: "spi-nand".into(),
                voltage: "3.3".into(),
                require_id_match: true,
            },
            bus: BusPolicy::default(),
            inputs: vec![ProjectInput {
                file: image,
                file_offset: 0,
                flash_offset: 0,
                length: 4,
                fill: 0xff,
            }],
            actions: vec!["preflight".into(), "program".into(), "verify".into()],
            nand: NandPolicy::default(),
        }
    }

    /* Each test owns its own image so the parallel test runner cannot delete
     * a file another test is still validating. */
    fn test_image(tag: &str) -> PathBuf {
        let path = std::env::temp_dir()
            .join(format!("qkflash-project-{tag}-{}.bin", std::process::id()));
        std::fs::write(&path, [0xff; 16]).unwrap();
        path
    }

    #[test]
    fn accepts_complete_spi_nand_recipe() {
        let image = test_image("accepts");
        let report = valid_recipe(image.clone())
            .validate(&ChipDatabase::embedded().unwrap())
            .unwrap();
        assert!(report.valid);
        let _ = std::fs::remove_file(image);
    }

    #[test]
    fn rejects_mismatched_kind_and_unknown_action() {
        let image = test_image("rejects");
        let database = ChipDatabase::embedded().unwrap();
        let mut recipe = valid_recipe(image.clone());
        recipe.chip.kind = "spi-nor".into();
        assert!(
            recipe
                .validate(&database)
                .unwrap_err()
                .to_string()
                .contains("does not match")
        );

        recipe.chip.kind = "spi-nand".into();
        recipe.actions.push("factory-magic".into());
        assert!(
            recipe
                .validate(&database)
                .unwrap_err()
                .to_string()
                .contains("unsupported project action")
        );
        let _ = std::fs::remove_file(image);
    }
}

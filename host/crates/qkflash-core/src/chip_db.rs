use crate::{ChipDefinition, ChipSummary, FlashKind};
use serde::Deserialize;
use thiserror::Error;

const EMBEDDED_DB: &str = include_str!("../../../resources/qkflash_chip_db.json");

#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error("SPI flash database is invalid: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Deserialize)]
struct DatabaseDocument {
    #[allow(dead_code)]
    schema: u32,
    devices: Vec<ChipDefinition>,
}

#[derive(Debug, Clone)]
pub struct ChipDatabase {
    chips: Vec<ChipDefinition>,
}

impl ChipDatabase {
    pub fn embedded() -> Result<Self, DatabaseError> {
        let mut document: DatabaseDocument = serde_json::from_str(EMBEDDED_DB)?;
        document
            .devices
            .retain(|chip| matches!(chip.kind, FlashKind::Nor | FlashKind::Nand));
        for chip in &mut document.devices {
            chip.name = chip.name.to_uppercase();
        }
        document.devices.sort_by(|a, b| {
            a.kind
                .label()
                .cmp(b.kind.label())
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(Self {
            chips: document.devices,
        })
    }

    pub fn all(&self) -> &[ChipDefinition] {
        &self.chips
    }

    pub fn summaries(&self, kind: Option<FlashKind>, programmable_only: bool) -> Vec<ChipSummary> {
        self.chips
            .iter()
            .filter(|chip| kind.is_none_or(|kind| chip.kind == kind))
            .filter(|chip| !programmable_only || chip.programmable)
            .map(ChipSummary::from)
            .collect()
    }

    pub fn by_name(&self, name: &str) -> Option<&ChipDefinition> {
        self.chips
            .iter()
            .find(|chip| chip.name.eq_ignore_ascii_case(name))
    }

    pub fn match_id(&self, id: &[u8]) -> Option<&ChipDefinition> {
        self.chips
            .iter()
            .filter(|chip| chip.id.len() >= 2 && id.starts_with(&chip.id))
            .max_by_key(|chip| (chip.id.len(), chip.extra.get("alias_of").is_none()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_database_contains_only_spi_nor_and_nand() {
        let db = ChipDatabase::embedded().unwrap();
        assert!(db.all().len() > 700);
        assert!(
            db.all()
                .iter()
                .all(|chip| matches!(chip.kind, FlashKind::Nor | FlashKind::Nand))
        );
        assert!(db.by_name("w25n01gv").is_some());
    }
}

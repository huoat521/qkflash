use crate::ChipDefinition;
use crate::protocol::crc32;
use thiserror::Error;

const PROFILE_MAGIC: u32 = 0x3350_4653;
const PROFILE_VERSION: u8 = 4;
const PROFILE_SIZE: usize = 261;
const OP_VALID: u8 = 0x80;
const BUS_NONE: u8 = 0;
const BUS_SINGLE: u8 = 1;

const FLAG_ENTER_4B: u32 = 1 << 0;
const FLAG_ECC_DEFAULT: u32 = 1 << 2;
const FLAG_NO_ERASE: u32 = 1 << 3;
const FLAG_RANDOMIZER: u32 = 1 << 4;
const FLAG_ENTER_4B_WREN: u32 = 1 << 5;
const FLAG_NOR_UNLOCK_SR: u32 = 1 << 6;
const FLAG_INIT_COMMAND_WREN: u32 = 1 << 7;
const FLAG_ECC_DISABLE: u32 = 1 << 8;

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("chip does not contain a programmable profile")]
    Missing,
    #[error("legacy SPI profile is malformed")]
    Invalid,
    #[error("flash capacity exceeds the protocol-v3 limit")]
    Capacity,
}

#[derive(Debug, Clone, Copy)]
pub struct ProfileOptions {
    pub maximum_bus_width: u8,
    pub maximum_frequency_khz: u32,
    pub spi_mode: Option<u8>,
    pub nand_ecc: Option<bool>,
}

impl Default for ProfileOptions {
    fn default() -> Self {
        Self {
            maximum_bus_width: 4,
            maximum_frequency_khz: 72_000,
            spi_mode: None,
            nand_ecc: None,
        }
    }
}

#[derive(Debug)]
struct LegacyProfile {
    kind: u8,
    id_method: u8,
    spi_mode: u8,
    flags: u8,
    freq_khz: u32,
    address_nbytes: u8,
    row_address_nbytes: u8,
    column_address_nbytes: u8,
    page_address_shift: u8,
    read_dummy_bytes: u8,
    read_id_cmd: u8,
    reset_cmd: u8,
    write_enable_cmd: u8,
    read_cmd: u8,
    page_read_cmd: u8,
    program_load_cmd: u8,
    program_execute_cmd: u8,
    erase_cmd: u8,
    get_feature_cmd: u8,
    set_feature_cmd: u8,
    status_feature_addr: u8,
    config_feature_addr: u8,
    block_lock_feature_addr: u8,
    busy_mask: u8,
    busy_match: u8,
    program_fail_mask: u8,
    erase_fail_mask: u8,
    ecc_enable_mask: u8,
    ecc_status_mask: u8,
    ecc_uncorrectable: u8,
    enter_4byte_cmd: u8,
    exit_4byte_cmd: u8,
}

impl LegacyProfile {
    fn parse(chip: &ChipDefinition) -> Result<Self, ProfileError> {
        let bytes = hex::decode(&chip.profile_hex).map_err(|_| ProfileError::Invalid)?;
        if bytes.len() != 41
            || u32::from_le_bytes(bytes[0..4].try_into().unwrap()) != 0x3250_4653
            || bytes[4] != 2
            || bytes[5] != 41
        {
            return Err(ProfileError::Invalid);
        }
        Ok(Self {
            kind: bytes[6],
            id_method: bytes[7],
            spi_mode: bytes[8],
            flags: bytes[9],
            freq_khz: u32::from_le_bytes(bytes[10..14].try_into().unwrap()),
            address_nbytes: bytes[14],
            row_address_nbytes: bytes[15],
            column_address_nbytes: bytes[16],
            page_address_shift: bytes[17],
            read_dummy_bytes: bytes[18],
            read_id_cmd: bytes[19],
            reset_cmd: bytes[20],
            write_enable_cmd: bytes[21],
            read_cmd: bytes[22],
            page_read_cmd: bytes[23],
            program_load_cmd: bytes[24],
            program_execute_cmd: bytes[25],
            erase_cmd: bytes[26],
            get_feature_cmd: bytes[27],
            set_feature_cmd: bytes[28],
            status_feature_addr: bytes[29],
            config_feature_addr: bytes[30],
            block_lock_feature_addr: bytes[31],
            busy_mask: bytes[32],
            busy_match: bytes[33],
            program_fail_mask: bytes[34],
            erase_fail_mask: bytes[35],
            ecc_enable_mask: bytes[36],
            ecc_status_mask: bytes[37],
            ecc_uncorrectable: bytes[38],
            enter_4byte_cmd: bytes[39],
            exit_4byte_cmd: bytes[40],
        })
    }
}

fn put_u16(buffer: &mut [u8], offset: usize, value: u16) {
    buffer[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}
fn put_u32(buffer: &mut [u8], offset: usize, value: u32) {
    buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn set_op(
    buffer: &mut [u8],
    offset: usize,
    opcode: u8,
    address_bytes: u8,
    dummy_cycles: u8,
    data_width: u8,
) {
    buffer[offset] = opcode;
    buffer[offset + 1] = BUS_SINGLE;
    buffer[offset + 2] = if address_bytes > 0 {
        BUS_SINGLE
    } else {
        BUS_NONE
    };
    buffer[offset + 3] = data_width;
    buffer[offset + 4] = address_bytes;
    buffer[offset + 5] = dummy_cycles;
    buffer[offset + 6] = OP_VALID;
}

fn clear_op(buffer: &mut [u8], offset: usize) {
    buffer[offset..offset + 8].fill(0);
}

fn json_u8(value: &serde_json::Value, key: &str, default: u8) -> u8 {
    value
        .get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as u8)
        .unwrap_or(default)
}

pub fn build_profile(
    chip: &ChipDefinition,
    options: ProfileOptions,
) -> Result<Vec<u8>, ProfileError> {
    if !chip.programmable || chip.profile_hex.is_empty() {
        return Err(ProfileError::Missing);
    }
    if chip.total_size > u32::MAX as u64 {
        return Err(ProfileError::Capacity);
    }
    let legacy = LegacyProfile::parse(chip)?;
    let mut profile = vec![0u8; PROFILE_SIZE];
    put_u32(&mut profile, 0, PROFILE_MAGIC);
    put_u16(&mut profile, 4, PROFILE_SIZE as u16);
    profile[6] = PROFILE_VERSION;
    profile[7] = legacy.kind;
    let mut flags = legacy.flags as u32;
    if legacy.kind == 1 && legacy.ecc_enable_mask != 0 {
        if let Some(enable) = options.nand_ecc {
            if enable {
                flags |= FLAG_ECC_DEFAULT;
                flags &= !FLAG_ECC_DISABLE;
            } else {
                flags &= !FLAG_ECC_DEFAULT;
                flags |= FLAG_ECC_DISABLE;
            }
        }
    }
    put_u32(&mut profile, 8, flags);
    let database_maximum = chip
        .extra
        .get("max_frequency_khz")
        .and_then(|value| value.as_u64())
        .unwrap_or(legacy.freq_khz as u64)
        .clamp(1_000, u32::MAX as u64) as u32;
    let mut frequency = database_maximum;
    if options.maximum_frequency_khz > 0 {
        frequency = frequency.min(options.maximum_frequency_khz);
    }
    put_u32(&mut profile, 12, frequency);
    put_u32(&mut profile, 16, chip.total_size as u32);
    put_u32(&mut profile, 20, chip.page_size);
    put_u32(&mut profile, 24, chip.oob_size);
    let pages_per_block = if chip.page_size > 0 {
        chip.block_size / chip.page_size
    } else {
        0
    };
    let block_count = if chip.block_size > 0 {
        chip.total_size as u32 / chip.block_size
    } else {
        0
    };
    put_u32(&mut profile, 28, pages_per_block);
    put_u32(&mut profile, 32, block_count);
    profile[36] = options.spi_mode.unwrap_or(legacy.spi_mode);
    profile[37] = legacy.id_method;
    profile[38] = legacy.row_address_nbytes;
    profile[39] = legacy.column_address_nbytes;
    profile[40] = legacy.page_address_shift;
    profile[41] = 16;
    profile[42] = chip.bbm_offset;
    profile[44] = legacy.status_feature_addr;
    profile[45] = legacy.config_feature_addr;
    profile[46] = legacy.block_lock_feature_addr;
    profile[47] = legacy.busy_mask;
    profile[48] = legacy.busy_match;
    profile[49] = legacy.program_fail_mask;
    profile[50] = legacy.erase_fail_mask;
    profile[51] = legacy.ecc_enable_mask;
    profile[52] = legacy.ecc_status_mask;
    profile[53] = legacy.ecc_uncorrectable;
    profile[56] = chip
        .extra
        .get("ecc_status_shift")
        .and_then(|v| v.as_u64())
        .unwrap_or(4) as u8;
    profile[57] = chip
        .extra
        .get("targets")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as u8;
    profile[58] = chip
        .extra
        .get("luns_per_target")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as u8;
    let default_map = if legacy.ecc_status_mask != 0 {
        1u16 << ((legacy.ecc_uncorrectable & legacy.ecc_status_mask) >> 4)
    } else {
        0
    };
    put_u16(
        &mut profile,
        61,
        chip.extra
            .get("ecc_uncorrectable_map")
            .and_then(|v| v.as_u64())
            .unwrap_or(default_map as u64) as u16,
    );
    let pages_total = block_count.saturating_mul(pages_per_block);
    let target_count = profile[57];
    put_u32(
        &mut profile,
        69,
        if target_count > 1 {
            pages_total / target_count as u32
        } else {
            pages_total
        },
    );
    put_u32(&mut profile, 73, 5_000);
    put_u32(&mut profile, 77, 5_000);
    put_u32(&mut profile, 81, 3_000_000);
    put_u32(&mut profile, 85, 180_000_000);

    let id_address = if legacy.id_method == 1 { 1 } else { 0 };
    let id_dummy = if legacy.id_method == 2 { 8 } else { 0 };
    set_op(
        &mut profile,
        89,
        legacy.read_id_cmd,
        id_address,
        id_dummy,
        BUS_SINGLE,
    );
    if legacy.reset_cmd == 0x99 {
        set_op(&mut profile, 97, 0x66, 0, 0, BUS_NONE);
    }
    if legacy.kind == 1 || legacy.reset_cmd != 0xff {
        set_op(&mut profile, 105, legacy.reset_cmd, 0, 0, BUS_NONE);
    }
    set_op(&mut profile, 113, legacy.write_enable_cmd, 0, 0, BUS_NONE);
    let main_address = if legacy.kind == 1 {
        legacy.column_address_nbytes
    } else {
        legacy.address_nbytes
    };
    set_op(
        &mut profile,
        121,
        legacy.read_cmd,
        main_address,
        legacy.read_dummy_bytes.saturating_mul(8),
        BUS_SINGLE,
    );
    if legacy.kind == 1 {
        set_op(
            &mut profile,
            129,
            legacy.page_read_cmd,
            legacy.row_address_nbytes,
            0,
            BUS_NONE,
        );
    }
    set_op(
        &mut profile,
        137,
        legacy.program_load_cmd,
        main_address,
        0,
        BUS_SINGLE,
    );
    if legacy.kind == 1 {
        set_op(
            &mut profile,
            145,
            legacy.program_execute_cmd,
            legacy.row_address_nbytes,
            0,
            BUS_NONE,
        );
    }
    let erase_address = if legacy.kind == 1 {
        legacy.row_address_nbytes
    } else {
        legacy.address_nbytes
    };
    set_op(
        &mut profile,
        153,
        legacy.erase_cmd,
        erase_address,
        0,
        BUS_NONE,
    );
    set_op(
        &mut profile,
        161,
        legacy.get_feature_cmd,
        if legacy.kind == 1 { 1 } else { 0 },
        0,
        BUS_SINGLE,
    );
    if legacy.set_feature_cmd != 0xff {
        set_op(&mut profile, 169, legacy.set_feature_cmd, 1, 0, BUS_SINGLE);
    }
    if legacy.enter_4byte_cmd != 0xff {
        set_op(&mut profile, 177, legacy.enter_4byte_cmd, 0, 0, BUS_NONE);
    }
    if legacy.exit_4byte_cmd != 0xff {
        set_op(&mut profile, 185, legacy.exit_4byte_cmd, 0, 0, BUS_NONE);
    }

    let read = &chip.f723_ops.read;
    let program = &chip.f723_ops.program;
    let read_width = json_u8(read, "data_buswidth", 1);
    let read_address_width = json_u8(read, "address_buswidth", 1);
    let program_width = json_u8(program, "data_buswidth", 1);
    if read_width <= options.maximum_bus_width
        && read_address_width <= options.maximum_bus_width
        && program_width <= options.maximum_bus_width
    {
        profile[121] = json_u8(read, "opcode", profile[121]);
        profile[123] = read_address_width;
        profile[124] = read_width;
        profile[126] = json_u8(read, "dummy_cycles", profile[126]);
        profile[137] = json_u8(program, "opcode", profile[137]);
        profile[140] = program_width;
    }

    if let Some(randomizer) = chip.extra.get("randomizer") {
        flags |= FLAG_RANDOMIZER;
        profile[63] = json_u8(randomizer, "feature_addr", 0);
        profile[64] = json_u8(randomizer, "mask", 0);
        profile[65] = json_u8(randomizer, "value", 0);
    }
    if let Some(select) = chip.extra.get("target_select") {
        let address_nbytes = json_u8(select, "address_nbytes", 0);
        set_op(
            &mut profile,
            193,
            json_u8(select, "opcode", 0),
            address_nbytes,
            0,
            BUS_SINGLE,
        );
        profile[59] = json_u8(select, "data_shift", 0);
        profile[60] = json_u8(select, "address", 0);
    }
    if chip
        .extra
        .get("no_erase")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        flags |= FLAG_NO_ERASE;
        clear_op(&mut profile, 153);
    }
    match chip.extra.get("unlock").and_then(|v| v.as_str()) {
        Some("status-register") => {
            flags |= FLAG_NOR_UNLOCK_SR;
            profile[66] = chip
                .extra
                .get("unlock_mask")
                .and_then(|v| v.as_u64())
                .unwrap_or(0x9c) as u8;
            set_op(&mut profile, 169, 0x01, 0, 0, BUS_SINGLE);
        }
        Some("global-block-unlock") => {
            flags |= FLAG_INIT_COMMAND_WREN;
            set_op(&mut profile, 201, 0x98, 0, 0, BUS_NONE);
        }
        _ => {}
    }
    match chip.extra.get("address_mode").and_then(|v| v.as_str()) {
        Some("4byte-opcodes") => {
            set_op(&mut profile, 121, 0x13, 4, 0, BUS_SINGLE);
            set_op(&mut profile, 137, 0x12, 4, 0, BUS_SINGLE);
            set_op(
                &mut profile,
                153,
                if legacy.erase_cmd == 0xd8 { 0xdc } else { 0x21 },
                4,
                0,
                BUS_NONE,
            );
        }
        Some("enter-4byte") => {
            flags |= FLAG_ENTER_4B | FLAG_ENTER_4B_WREN;
            profile[125] = 4;
            profile[141] = 4;
            profile[157] = 4;
            set_op(&mut profile, 177, 0xb7, 0, 0, BUS_NONE);
            set_op(&mut profile, 185, 0xe9, 0, 0, BUS_NONE);
        }
        _ => {}
    }
    put_u32(&mut profile, 8, flags);
    let profile_crc = crc32(&profile[..257]);
    put_u32(&mut profile, 257, profile_crc);
    Ok(profile)
}

pub fn profile_bus_widths(profile: &[u8]) -> (u8, u8) {
    (
        profile.get(124).copied().unwrap_or(1),
        profile.get(140).copied().unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChipDatabase;

    #[test]
    fn builds_protocol_v3_profile_for_common_nand() {
        let db = ChipDatabase::embedded().unwrap();
        let chip = db.by_name("W25N01GV").unwrap();
        let profile = build_profile(chip, ProfileOptions::default()).unwrap();
        assert_eq!(profile.len(), 261);
        assert_eq!(&profile[..4], b"SFP3");
        assert_eq!(
            u32::from_le_bytes(profile[257..261].try_into().unwrap()),
            crc32(&profile[..257])
        );
    }

    #[test]
    fn nand_ecc_policy_is_explicit_and_defaults_to_enabled() {
        let db = ChipDatabase::embedded().unwrap();
        let chip = db.by_name("W25N01GV").unwrap();
        let enabled = build_profile(
            chip,
            ProfileOptions {
                nand_ecc: Some(true),
                ..ProfileOptions::default()
            },
        )
        .unwrap();
        let disabled = build_profile(
            chip,
            ProfileOptions {
                nand_ecc: Some(false),
                ..ProfileOptions::default()
            },
        )
        .unwrap();
        let enabled_flags = u32::from_le_bytes(enabled[8..12].try_into().unwrap());
        let disabled_flags = u32::from_le_bytes(disabled[8..12].try_into().unwrap());
        assert_ne!(enabled_flags & FLAG_ECC_DEFAULT, 0);
        assert_eq!(enabled_flags & FLAG_ECC_DISABLE, 0);
        assert_eq!(disabled_flags & FLAG_ECC_DEFAULT, 0);
        assert_ne!(disabled_flags & FLAG_ECC_DISABLE, 0);
    }
}

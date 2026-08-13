/*  Copyright (C) 2026 QKFLASH authors
 *  This program is free software; you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License version 3.
 */

#ifndef QKFLASH_SPI_FLASH_PROFILE_H
#define QKFLASH_SPI_FLASH_PROFILE_H

#include <stdint.h>

#define SPI_FLASH_PROFILE_MAGIC 0x32504653UL /* "SFP2" */
#define SPI_FLASH_PROFILE_VERSION 2
#define SPI_FLASH_CMD_NONE 0xff

enum spi_flash_kind
{
    SPI_FLASH_KIND_NOR = 0,
    SPI_FLASH_KIND_NAND = 1,
    SPI_FLASH_KIND_DATAFLASH = 2,
};

enum spi_flash_id_method
{
    SPI_FLASH_ID_OPCODE = 0,
    SPI_FLASH_ID_OPCODE_ADDR = 1,
    SPI_FLASH_ID_OPCODE_DUMMY = 2,
};

enum spi_flash_profile_flags
{
    SPI_FLASH_PROFILE_F_ENTER_4B = 1U << 0,
    SPI_FLASH_PROFILE_F_UNLOCK = 1U << 1,
    SPI_FLASH_PROFILE_F_ECC_DEFAULT = 1U << 2,
    SPI_FLASH_PROFILE_F_NO_ERASE = 1U << 3,
    SPI_FLASH_PROFILE_F_RANDOMIZER = 1U << 4,
    SPI_FLASH_PROFILE_F_ENTER_4B_WREN = 1U << 5,
    SPI_FLASH_PROFILE_F_NOR_UNLOCK_SR = 1U << 6,
    SPI_FLASH_PROFILE_F_INIT_COMMAND_WREN = 1U << 7,
    /* V3 profiles use a 32-bit flags field.  This host-selected flag makes
     * the NAND ECC policy explicit instead of relying on the chip's power-on
     * state. */
    SPI_FLASH_PROFILE_F_ECC_DISABLE = 1U << 8,
};

/*
 * The profile is deliberately 41 bytes.  Together with the existing packed
 * 23-byte configuration command it fits exactly in one USB FS packet.  The PC
 * resolves SFDP and operation variants before sending this selected profile.
 */
typedef struct __attribute__((__packed__))
{
    uint32_t magic;
    uint8_t version;
    uint8_t size;
    uint8_t kind;
    uint8_t id_method;
    uint8_t spi_mode;
    uint8_t flags;
    uint32_t freq_khz;

    uint8_t address_nbytes;
    uint8_t row_address_nbytes;
    uint8_t column_address_nbytes;
    uint8_t page_address_shift;
    uint8_t read_dummy_bytes;

    uint8_t read_id_cmd;
    uint8_t reset_cmd;
    uint8_t write_enable_cmd;
    uint8_t read_cmd;
    uint8_t page_read_cmd;
    uint8_t program_load_cmd;
    uint8_t program_execute_cmd;
    uint8_t erase_cmd;

    uint8_t get_feature_cmd;
    uint8_t set_feature_cmd;
    uint8_t status_feature_addr;
    uint8_t config_feature_addr;
    uint8_t block_lock_feature_addr;

    uint8_t busy_mask;
    uint8_t busy_match;
    uint8_t program_fail_mask;
    uint8_t erase_fail_mask;
    uint8_t ecc_enable_mask;
    uint8_t ecc_status_mask;
    uint8_t ecc_uncorrectable;

    uint8_t enter_4byte_cmd;
    uint8_t exit_4byte_cmd;
} spi_flash_profile_t;

#endif /* QKFLASH_SPI_FLASH_PROFILE_H */

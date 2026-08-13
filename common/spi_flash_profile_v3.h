/* Copyright (C) 2026 QKFLASH authors */

#ifndef QKFLASH_SPI_FLASH_PROFILE_V3_H
#define QKFLASH_SPI_FLASH_PROFILE_V3_H

#include <stdint.h>
#include "spi_flash_profile.h"

#define SPI_FLASH_PROFILE_V3_MAGIC 0x33504653UL /* "SFP3" */
#define SPI_FLASH_PROFILE_V3_VERSION 4U

enum spi_mem_bus_width
{
    SPI_MEM_BUS_NONE = 0,
    SPI_MEM_BUS_1 = 1,
    SPI_MEM_BUS_2 = 2,
    SPI_MEM_BUS_4 = 4,
};

enum spi_mem_op_flags
{
    SPI_MEM_OP_F_DTR = 1U << 0,
    SPI_MEM_OP_F_SEND_INSTRUCTION_ONCE = 1U << 1,
    /* Validity is explicit because 0xff is a real SPI NAND RESET opcode. */
    SPI_MEM_OP_F_VALID = 1U << 7,
};

typedef struct __attribute__((packed))
{
    uint8_t opcode;
    uint8_t instruction_width;
    uint8_t address_width;
    uint8_t data_width;
    uint8_t address_nbytes;
    uint8_t dummy_cycles;
    uint8_t flags;
    uint8_t reserved;
} spi_mem_op_profile_v3_t;

#define SPI_FLASH_MAX_ERASE_TYPES 4U

typedef struct __attribute__((packed))
{
    uint32_t size;
    spi_mem_op_profile_v3_t operation;
} spi_flash_erase_type_v3_t;

typedef struct __attribute__((packed))
{
    uint32_t magic;
    uint16_t size;
    uint8_t version;
    uint8_t kind;
    uint32_t flags;
    uint32_t max_freq_khz;
    uint32_t capacity_bytes;
    uint32_t page_size;
    uint32_t spare_size;
    uint32_t pages_per_block;
    uint32_t block_count;

    uint8_t spi_mode;
    uint8_t id_method;
    uint8_t row_address_nbytes;
    uint8_t column_address_nbytes;
    uint8_t page_address_shift;
    uint8_t id_length;
    uint8_t bad_block_mark_offset;
    uint8_t reserved0;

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
    uint8_t quad_enable_mask;
    uint8_t quad_enable_value;

    uint8_t ecc_status_shift;
    uint8_t target_count;
    uint8_t luns_per_target;
    uint8_t target_select_data_shift;
    uint8_t target_select_address;
    uint16_t ecc_uncorrectable_map;
    uint8_t randomizer_feature_addr;
    uint8_t randomizer_enable_mask;
    uint8_t randomizer_enable_value;
    uint8_t nor_unlock_status_mask;
    uint8_t init_command_value;
    uint8_t erase_type_count;
    uint32_t pages_per_target;

    uint32_t page_read_timeout_us;
    uint32_t page_program_timeout_us;
    uint32_t block_erase_timeout_us;
    uint32_t chip_erase_timeout_us;

    spi_mem_op_profile_v3_t read_id;
    spi_mem_op_profile_v3_t reset_enable;
    spi_mem_op_profile_v3_t reset;
    spi_mem_op_profile_v3_t write_enable;
    spi_mem_op_profile_v3_t read;
    spi_mem_op_profile_v3_t page_read;
    spi_mem_op_profile_v3_t program_load;
    spi_mem_op_profile_v3_t program_execute;
    spi_mem_op_profile_v3_t erase;
    spi_mem_op_profile_v3_t get_feature;
    spi_mem_op_profile_v3_t set_feature;
    spi_mem_op_profile_v3_t enter_4byte;
    spi_mem_op_profile_v3_t exit_4byte;
    spi_mem_op_profile_v3_t target_select;
    spi_mem_op_profile_v3_t init_command;
    spi_flash_erase_type_v3_t erase_types[SPI_FLASH_MAX_ERASE_TYPES];

    uint32_t profile_crc32;
} spi_flash_profile_v3_t;

#if defined(__cplusplus)
static_assert(sizeof(spi_flash_profile_v3_t) == 261U,
    "profile ABI size changed; bump the profile version");
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
_Static_assert(sizeof(spi_flash_profile_v3_t) == 261U,
    "profile ABI size changed; bump the profile version");
#endif

#endif /* QKFLASH_SPI_FLASH_PROFILE_V3_H */

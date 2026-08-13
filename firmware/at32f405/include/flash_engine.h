#ifndef QKFLASH_AT32_FLASH_ENGINE_H
#define QKFLASH_AT32_FLASH_ENGINE_H

#include "spi_flash_profile_v3.h"
#include <stdbool.h>
#include <stdint.h>

int flash_engine_set_profile(const spi_flash_profile_v3_t *profile, uint32_t size);
uint32_t flash_engine_frequency_khz(void);
int flash_engine_probe_id(uint8_t *id, uint32_t size);
/* Probe the standard JEDEC RDID command without a chip-specific profile. */
int flash_engine_probe_id_generic(uint8_t *id, uint32_t size, uint8_t mode);
int flash_engine_read_sfdp(uint32_t address, uint8_t *data, uint32_t size);
int flash_engine_scan_bad_blocks(uint8_t *bitmap, uint32_t bitmap_size, uint32_t *block_count);
int flash_engine_read(uint32_t address, uint8_t *data, uint32_t size);
int flash_engine_read_raw(uint32_t address, uint8_t *data, uint32_t size);
uint32_t flash_engine_stream_chunk_size(bool raw);
int flash_engine_program(uint32_t address, const uint8_t *data, uint32_t size);
int flash_engine_program_raw(uint32_t address, const uint8_t *data, uint32_t size);
int flash_engine_program_stream(uint32_t address, const uint8_t *data, uint32_t size, bool raw,
                                bool skip_blank_pages);
int flash_engine_erase(uint32_t address, uint32_t size);
void flash_engine_abort(void);
int flash_engine_release(void);

#endif /* QKFLASH_AT32_FLASH_ENGINE_H */

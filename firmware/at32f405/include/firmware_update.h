#ifndef QKFLASH_AT32_FIRMWARE_UPDATE_H
#define QKFLASH_AT32_FIRMWARE_UPDATE_H

#include "np_protocol_v3.h"
#include <stdbool.h>
#include <stdint.h>

bool firmware_update_begin(const np_v3_firmware_manifest_t *manifest);
bool firmware_update_write(uint32_t offset, const uint8_t *data, uint32_t size, uint32_t *accepted);
bool firmware_update_commit(void);
void firmware_update_abort(void);

#endif

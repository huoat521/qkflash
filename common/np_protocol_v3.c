/* Copyright (C) 2026 QKFLASH authors */

#include "np_protocol_v3.h"

uint32_t np_v3_crc32(const void *data, uint32_t size)
{
    /* Reflected CRC-32/ISO-HDLC, processed four bits at a time.  The former
     * bit-at-a-time implementation performed eight dependent iterations per
     * byte and consumed most of the AT32 read path.  A 16-entry table keeps
     * the firmware footprint small while reducing that work to two lookups. */
    static const uint32_t table[16] = {
        0x00000000U, 0x1db71064U, 0x3b6e20c8U, 0x26d930acU, 0x76dc4190U, 0x6b6b51f4U,
        0x4db26158U, 0x5005713cU, 0xedb88320U, 0xf00f9344U, 0xd6d6a3e8U, 0xcb61b38cU,
        0x9b64c2b0U, 0x86d3d2d4U, 0xa00ae278U, 0xbdbdf21cU,
    };
    const uint8_t *p = (const uint8_t *)data;
    uint32_t crc = 0xffffffffU;

    while (size--)
    {
        crc ^= *p++;
        crc = (crc >> 4) ^ table[crc & 0x0fU];
        crc = (crc >> 4) ^ table[crc & 0x0fU];
    }
    return ~crc;
}

uint32_t np_v3_header_crc32(const np_v3_header_t *header)
{
    return np_v3_crc32(header, NP_V3_HEADER_SIZE - sizeof(uint32_t));
}

/* Copyright (C) 2026 QKFLASH authors */

#ifndef QKFLASH_NP_PROTOCOL_V3_H
#define QKFLASH_NP_PROTOCOL_V3_H

#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

#define NP_V3_MAGIC 0x334F444EU /* "NDO3" little endian */
#define NP_V3_VERSION 3U
#define NP_V3_HEADER_SIZE 32U
#define NP_V3_MAX_PAYLOAD (64U * 1024U)

    enum np_v3_opcode
    {
        NP_V3_OP_GET_CAPS = 0x01,
        NP_V3_OP_GET_VERSION = 0x02,
        NP_V3_OP_SET_PROFILE = 0x10,
        NP_V3_OP_PROBE_ID = 0x11,
        NP_V3_OP_SCAN_BAD_BLOCKS = 0x12,
        NP_V3_OP_READ_SFDP = 0x13,
        NP_V3_OP_USB_BENCHMARK = 0x14,
        NP_V3_OP_USB_STREAM_BEGIN = 0x15,
        NP_V3_OP_USB_STREAM_STATUS = 0x16,
        NP_V3_OP_FLASH_READ_STREAM_BEGIN = 0x17,
        NP_V3_OP_FLASH_READ_STREAM_STATUS = 0x18,
        NP_V3_OP_FLASH_WRITE_STREAM_BEGIN = 0x19,
        NP_V3_OP_FLASH_WRITE_STREAM_STATUS = 0x1a,
        NP_V3_OP_READ = 0x20,
        NP_V3_OP_PROGRAM = 0x21,
        NP_V3_OP_ERASE = 0x22,
        NP_V3_OP_VERIFY = 0x23,
        NP_V3_OP_READ_RAW = 0x24,
        NP_V3_OP_PROGRAM_RAW = 0x25,
        NP_V3_OP_ABORT = 0x2f,
        NP_V3_OP_TARGET_ENABLE = 0x30,
        NP_V3_OP_GET_TARGET_STATE = 0x31,
        NP_V3_OP_RELEASE_FLASH = 0x32,
        /* Read a JEDEC ID at an explicitly selected target voltage without
         * loading a chip-specific flash profile. */
        NP_V3_OP_AUTO_PROBE_ID = 0x33,
        NP_V3_OP_REBOOT_BOOTLOADER = 0x40,
        NP_V3_OP_FW_BEGIN = 0x41,
        NP_V3_OP_FW_DATA = 0x42,
        NP_V3_OP_FW_COMMIT = 0x43,
        NP_V3_OP_FW_CONFIRM = 0x44,
    };

    enum np_v3_usb_benchmark_mode
    {
        NP_V3_USB_BENCHMARK_DOWNLOAD = 0,
        NP_V3_USB_BENCHMARK_UPLOAD = 1,
    };

    enum np_v3_usb_stream_verify_mode
    {
        /* Zero preserves compatibility with the first streaming firmware. */
        NP_V3_USB_STREAM_VERIFY_FULL = 0,
        NP_V3_USB_STREAM_VERIFY_NONE = 1,
    };

#define NP_V3_USB_STREAM_MODE_MASK 0xffU
#define NP_V3_USB_STREAM_VERIFY_SHIFT 8U
#define NP_V3_USB_STREAM_VERIFY_MASK 0xffU

    enum np_v3_usb_stream_flags
    {
        /* Upload streams only.  The host promises to alternate its OUT
         * transfers between the two bulk OUT endpoints, starting with the
         * first, so the device can keep one endpoint armed while the other
         * completes.  Only set this when the device reports
         * NP_V3_CAP_USB_DUAL_OUT; older firmware rejects the request. */
        NP_V3_USB_STREAM_F_DUAL_OUT = 1U << 16,
    };

    enum np_v3_flash_stream_mode
    {
        NP_V3_FLASH_STREAM_MAIN = 0,
        NP_V3_FLASH_STREAM_RAW = 1,
    };

    enum np_v3_flash_stream_flags
    {
        /* Valid for write streams after an erase.  A complete erased main page,
         * or complete erased main+OOB page in raw mode, is not programmed. */
        NP_V3_FLASH_STREAM_F_SKIP_BLANK_PAGES = 1U << 0,
    };

    typedef struct __attribute__((packed))
    {
        uint8_t mode;
        uint8_t flags;
        uint8_t reserved[2];
    } np_v3_flash_stream_options_t;

    enum np_v3_flags
    {
        NP_V3_F_RESPONSE = 1U << 0,
        NP_V3_F_MORE = 1U << 1,
        NP_V3_F_RETRY = 1U << 2,
    };

    enum np_v3_auto_probe_mode
    {
        NP_V3_AUTO_PROBE_STANDARD = 0,
        NP_V3_AUTO_PROBE_ADDRESS = 1,
        NP_V3_AUTO_PROBE_DUMMY = 2,
    };

#define NP_V3_AUTO_PROBE_MODE_SHIFT 16U
#define NP_V3_AUTO_PROBE_LENGTH_MASK 0xffffU

    enum np_v3_status
    {
        NP_V3_STATUS_OK = 0,
        NP_V3_STATUS_BAD_MAGIC = 1,
        NP_V3_STATUS_BAD_VERSION = 2,
        NP_V3_STATUS_BAD_HEADER_CRC = 3,
        NP_V3_STATUS_BAD_PAYLOAD_CRC = 4,
        NP_V3_STATUS_BAD_LENGTH = 5,
        NP_V3_STATUS_UNSUPPORTED = 6,
        NP_V3_STATUS_INVALID_ARGUMENT = 7,
        NP_V3_STATUS_NOT_CONFIGURED = 8,
        NP_V3_STATUS_BUSY = 9,
        NP_V3_STATUS_IO_ERROR = 10,
        NP_V3_STATUS_TIMEOUT = 11,
        NP_V3_STATUS_CANCELLED = 12,
        NP_V3_STATUS_VOLTAGE_MISMATCH = 13,
        NP_V3_STATUS_VERIFY_FAILED = 14,
        NP_V3_STATUS_NOT_BLANK = 15,
    };

    /* Returned in response.argument1 when status is NP_V3_STATUS_IO_ERROR so
     * the host can explain which flash step failed instead of a bare "10". */
    enum np_flash_fault
    {
        NP_FLASH_FAULT_NONE = 0,
        NP_FLASH_FAULT_GENERIC = 1,
        NP_FLASH_FAULT_NOT_CONFIGURED = 2,
        NP_FLASH_FAULT_QSPI = 3,
        NP_FLASH_FAULT_TIMEOUT = 4,
        NP_FLASH_FAULT_PROFILE = 5,
        NP_FLASH_FAULT_RESET = 6,
        NP_FLASH_FAULT_FEATURE = 7,
        NP_FLASH_FAULT_PAGE_READ = 8,
        NP_FLASH_FAULT_DATA = 9,
        NP_FLASH_FAULT_PROGRAM = 10,
        NP_FLASH_FAULT_ERASE = 11,
        NP_FLASH_FAULT_PROBE = 12,
        NP_FLASH_FAULT_BUSY_WAIT = 13,
        NP_FLASH_FAULT_ABORT = 14,
        NP_FLASH_FAULT_BAD_BLOCK_SCAN = 15,
    };

    typedef struct __attribute__((packed))
    {
        uint32_t magic;
        uint8_t version;
        uint8_t header_size;
        uint8_t opcode;
        uint8_t flags;
        uint32_t sequence;
        uint32_t argument0;
        uint32_t argument1;
        uint32_t payload_length;
        uint32_t payload_crc32;
        uint32_t header_crc32;
    } np_v3_header_t;

    typedef struct __attribute__((packed))
    {
        uint32_t capability_bits;
        uint32_t max_payload;
        uint32_t max_qspi_khz;
        uint16_t usb_packet_size;
        uint8_t protocol_version;
        uint8_t profile_version;
        uint8_t read_buffer_count;
        uint8_t write_buffer_count;
        uint8_t reserved[14];
    } np_v3_capabilities_t;

#define NP_FW_MANIFEST_MAGIC 0x33555746U /* "FWU3" */

    typedef struct __attribute__((packed))
    {
        uint32_t magic;
        uint32_t image_length;
        uint32_t image_crc32;
        uint32_t target_slot;
        uint32_t version;
        uint32_t reserved[3];
    } np_v3_firmware_manifest_t;

    enum np_v3_capability
    {
        NP_V3_CAP_USB_HS = 1U << 0,
        NP_V3_CAP_WINUSB = 1U << 1,
        NP_V3_CAP_QSPI_1_1_1 = 1U << 2,
        NP_V3_CAP_QSPI_1_1_2 = 1U << 3,
        NP_V3_CAP_QSPI_1_2_2 = 1U << 4,
        NP_V3_CAP_QSPI_1_1_4 = 1U << 5,
        NP_V3_CAP_QSPI_1_4_4 = 1U << 6,
        NP_V3_CAP_SPI_NOR = 1U << 7,
        NP_V3_CAP_SPI_NAND = 1U << 8,
        NP_V3_CAP_DATAFLASH = 1U << 9,
        NP_V3_CAP_DUAL_IMAGE_UPDATE = 1U << 10,
        NP_V3_CAP_VOLTAGE_SENSE = 1U << 11,
        NP_V3_CAP_VOLTAGE_CONTROL = 1U << 12,
        NP_V3_CAP_SFDP = 1U << 13,
        NP_V3_CAP_MULTI_ERASE = 1U << 14,
        NP_V3_CAP_MULTI_TARGET_NAND = 1U << 15,
        NP_V3_CAP_EXPLICIT_NAND_ECC = 1U << 16,
        NP_V3_CAP_REPORT_ACTUAL_CLOCK = 1U << 17,
        NP_V3_CAP_USB_BENCHMARK = 1U << 18,
        NP_V3_CAP_USB_STREAM_BENCHMARK = 1U << 19,
        NP_V3_CAP_USB_STREAM_VERIFY_MODE = 1U << 20,
        NP_V3_CAP_FLASH_READ_STREAM = 1U << 21,
        NP_V3_CAP_FLASH_WRITE_STREAM = 1U << 22,
        NP_V3_CAP_FLASH_SKIP_BLANK_PAGES = 1U << 23,
        NP_V3_CAP_SPECIFIED_VOLTAGE_PROBE = 1U << 24,
        /* A second bulk OUT endpoint (0x02) is present and upload streams
         * accept NP_V3_USB_STREAM_F_DUAL_OUT. */
        NP_V3_CAP_USB_DUAL_OUT = 1U << 25,
    };

    static inline uint8_t np_v3_usb_benchmark_byte(uint32_t offset)
    {
        return (uint8_t)((offset * 131U + 0x5aU) & 0xffU);
    }

    uint32_t np_v3_crc32(const void *data, uint32_t size);
    uint32_t np_v3_header_crc32(const np_v3_header_t *header);

#ifdef __cplusplus
}
#endif

#endif /* QKFLASH_NP_PROTOCOL_V3_H */

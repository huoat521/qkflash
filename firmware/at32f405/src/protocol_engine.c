#include "protocol_engine.h"
#include "board.h"
#include "boot_control.h"
#include "firmware_update.h"
#include "flash_engine.h"
#include "np_compiler.h"
#include "np_protocol_v3.h"
#include "spi_flash_profile_v3.h"
#include "usb_device.h"
#include <stdbool.h>
#include <string.h>

#define FRAME_CAPACITY (NP_V3_HEADER_SIZE + NP_AT32_MAX_PAYLOAD)
#define FRAME_STORAGE_CAPACITY ((FRAME_CAPACITY + 511U) & ~511U)

typedef enum
{
    RX_HEADER,
    RX_PAYLOAD,
    RX_READY,
    TX_PENDING,
    TX_WAIT,
    STREAM_DOWNLOAD,
    STREAM_UPLOAD,
    STREAM_FLASH_READ,
    STREAM_FLASH_WRITE,
} protocol_state_t;

typedef enum
{
    USB_STREAM_IDLE,
    USB_STREAM_PENDING,
    USB_STREAM_ACTIVE,
    USB_STREAM_COMPLETE,
    USB_STREAM_FAILED,
} usb_stream_phase_t;

typedef struct
{
    usb_stream_phase_t phase;
    uint8_t mode;
    uint8_t verify_mode;
    uint8_t rx_buffer;
    bool clear_after_response;
    bool verify_failed;
    uint32_t total;
    uint32_t transferred;
    /* Bytes handed to the USB class, which runs ahead of `transferred`. */
    uint32_t queued;
    /* Value of the class-wide retired-byte counter when this stream began. */
    uint32_t tx_base;
    uint8_t tx_buffer;
} usb_stream_context_t;

typedef struct
{
    usb_stream_phase_t phase;
    uint8_t mode;
    uint8_t next_buffer;
    uint8_t ready_buffer;
    uint8_t tx_batch_count;
    bool buffer_ready;
    bool tx_batch_active;
    bool read_failed;
    bool clear_after_response;
    uint32_t start_address;
    uint32_t total;
    uint32_t chunk_size;
    uint32_t prepared;
    uint32_t transferred;
    uint32_t ready_size;
    uint32_t tx_batch_size;
} flash_read_stream_context_t;

typedef struct
{
    usb_stream_phase_t phase;
    uint8_t mode;
    uint8_t flags;
    uint8_t rx_buffer;
    bool write_failed;
    bool clear_after_response;
    uint32_t start_address;
    uint32_t total;
    uint32_t chunk_size;
    uint32_t transferred;
} flash_write_stream_context_t;

/* The OTG OUT DMA rounds its programmed receive size up to a 512-byte packet
 * boundary.  Keep guard storage for a malformed/full final packet even though
 * a valid protocol frame ends after FRAME_CAPACITY bytes. */
static uint8_t frames[2][FRAME_STORAGE_CAPACITY] __attribute__((aligned(32)));
static uint8_t active_buffer;
#define frame (frames[active_buffer])
static volatile protocol_state_t state;
static volatile uint32_t received;
static volatile uint32_t expected;
static bool reset_after_response;
static usb_stream_context_t usb_stream;
static flash_read_stream_context_t flash_read_stream;
static flash_write_stream_context_t flash_write_stream;
static uint32_t usb_stream_pattern_words[64];
static bool led_operation_active;

NP_STATIC_ASSERT(sizeof(np_v3_header_t) == NP_V3_HEADER_SIZE,
                 "protocol v3 header must remain 32 bytes");
NP_STATIC_ASSERT(sizeof(np_v3_flash_stream_options_t) == 4U,
                 "flash stream options must remain 4 bytes");

static void reset_receive(void)
{
    received = 0U;
    expected = NP_V3_HEADER_SIZE;
    state = RX_HEADER;
}

void protocol_engine_init(void)
{
    uint8_t *pattern = (uint8_t *)usb_stream_pattern_words;
    active_buffer = 0U;
    memset(&usb_stream, 0, sizeof(usb_stream));
    memset(&flash_read_stream, 0, sizeof(flash_read_stream));
    memset(&flash_write_stream, 0, sizeof(flash_write_stream));
    led_operation_active = false;
    for (uint32_t i = 0U; i < sizeof(usb_stream_pattern_words); ++i)
        pattern[i] = np_v3_usb_benchmark_byte(i);
    reset_receive();
}

static bool led_operation_command(uint8_t opcode)
{
    switch (opcode)
    {
    case NP_V3_OP_SET_PROFILE:
    case NP_V3_OP_PROBE_ID:
    case NP_V3_OP_AUTO_PROBE_ID:
    case NP_V3_OP_SCAN_BAD_BLOCKS:
    case NP_V3_OP_READ_SFDP:
    case NP_V3_OP_FLASH_READ_STREAM_BEGIN:
    case NP_V3_OP_FLASH_WRITE_STREAM_BEGIN:
    case NP_V3_OP_READ:
    case NP_V3_OP_PROGRAM:
    case NP_V3_OP_ERASE:
    case NP_V3_OP_VERIFY:
    case NP_V3_OP_READ_RAW:
    case NP_V3_OP_PROGRAM_RAW:
    case NP_V3_OP_FW_BEGIN:
    case NP_V3_OP_FW_COMMIT:
        return true;
    default:
        return false;
    }
}

static bool led_operation_deferred(uint8_t opcode)
{
    return opcode == NP_V3_OP_FLASH_READ_STREAM_BEGIN ||
           opcode == NP_V3_OP_FLASH_WRITE_STREAM_BEGIN || opcode == NP_V3_OP_FW_BEGIN;
}

static void finish_led_operation(bool success)
{
    if (!led_operation_active)
        return;
    board_led_operation_finish(success);
    led_operation_active = false;
}

void protocol_engine_receive(const uint8_t *data, uint32_t size)
{
    if (data == NULL || size == 0U || state == RX_READY || state == TX_PENDING || state == TX_WAIT)
        return;
    while (size != 0U && state != RX_READY)
    {
        uint32_t room = expected - received;
        uint32_t chunk = size < room ? size : room;
        /* usb_device_prepare_receive() normally DMA-writes directly into the
         * active protocol frame.  Keep the copy only for the first request,
         * which may arrive in the vendor class' bootstrap buffer. */
        if (data != &frame[received])
            memcpy(&frame[received], data, chunk);
        received += chunk;
        data += chunk;
        size -= chunk;

        if (state == RX_HEADER && received == NP_V3_HEADER_SIZE)
        {
            const np_v3_header_t *header = (const np_v3_header_t *)frame;
            if (header->payload_length > NP_AT32_MAX_PAYLOAD)
            {
                state = RX_READY;
                return;
            }
            expected = NP_V3_HEADER_SIZE + header->payload_length;
            state = expected == NP_V3_HEADER_SIZE ? RX_READY : RX_PAYLOAD;
        }
        else if (state == RX_PAYLOAD && received == expected)
            state = RX_READY;
    }

    /* A host sends exactly one request before waiting for its response. */
    if (size != 0U)
        reset_receive();
}

static enum np_v3_status validate(const np_v3_header_t *header)
{
    if (header->magic != NP_V3_MAGIC)
        return NP_V3_STATUS_BAD_MAGIC;
    if (header->version != NP_V3_VERSION || header->header_size != NP_V3_HEADER_SIZE)
        return NP_V3_STATUS_BAD_VERSION;
    if (header->payload_length > NP_AT32_MAX_PAYLOAD ||
        NP_V3_HEADER_SIZE + header->payload_length != received)
        return NP_V3_STATUS_BAD_LENGTH;
    if (np_v3_header_crc32(header) != header->header_crc32)
        return NP_V3_STATUS_BAD_HEADER_CRC;
    if (header->payload_length &&
        np_v3_crc32(&frame[NP_V3_HEADER_SIZE], header->payload_length) != header->payload_crc32)
        return NP_V3_STATUS_BAD_PAYLOAD_CRC;
    return NP_V3_STATUS_OK;
}

static enum np_v3_status handle_command(const np_v3_header_t *request, uint32_t *response_size,
                                        uint32_t *response_argument)
{
    uint8_t *payload = &frame[NP_V3_HEADER_SIZE];
    uint32_t size = 0U;
    int result = 0;

    *response_argument = 0U;
    switch (request->opcode)
    {
    case NP_V3_OP_GET_CAPS:
    {
        np_v3_capabilities_t caps = {0};
        caps.capability_bits =
            NP_V3_CAP_USB_HS | NP_V3_CAP_WINUSB | NP_V3_CAP_QSPI_1_1_1 | NP_V3_CAP_QSPI_1_1_2 |
            NP_V3_CAP_QSPI_1_2_2 | NP_V3_CAP_QSPI_1_1_4 | NP_V3_CAP_QSPI_1_4_4 | NP_V3_CAP_SPI_NOR |
            NP_V3_CAP_SPI_NAND | NP_V3_CAP_DATAFLASH | NP_V3_CAP_DUAL_IMAGE_UPDATE |
            NP_V3_CAP_VOLTAGE_SENSE | NP_V3_CAP_VOLTAGE_CONTROL | NP_V3_CAP_SFDP |
            NP_V3_CAP_MULTI_ERASE | NP_V3_CAP_MULTI_TARGET_NAND | NP_V3_CAP_EXPLICIT_NAND_ECC |
            NP_V3_CAP_REPORT_ACTUAL_CLOCK | NP_V3_CAP_USB_BENCHMARK |
            NP_V3_CAP_USB_STREAM_BENCHMARK | NP_V3_CAP_USB_STREAM_VERIFY_MODE |
            NP_V3_CAP_FLASH_READ_STREAM | NP_V3_CAP_FLASH_WRITE_STREAM |
            NP_V3_CAP_FLASH_SKIP_BLANK_PAGES | NP_V3_CAP_SPECIFIED_VOLTAGE_PROBE;
        caps.max_payload = NP_AT32_MAX_PAYLOAD;
        caps.max_qspi_khz = NP_BOARD_MAX_QSPI_KHZ;
        caps.usb_packet_size = 512U;
        caps.protocol_version = NP_V3_VERSION;
        caps.profile_version = SPI_FLASH_PROFILE_V3_VERSION;
        /* Flash read/write streams alternate the two DMA-safe SRAM frames.
         * Legacy request/response commands still use one frame at a time. */
        caps.read_buffer_count = 2U;
        caps.write_buffer_count = 2U;
        memcpy(payload, &caps, sizeof(caps));
        size = sizeof(caps);
        break;
    }
    case NP_V3_OP_GET_VERSION:
    {
        static const char version[] = NP_FIRMWARE_VERSION;
        memcpy(payload, version, sizeof(version));
        size = sizeof(version);
        *response_argument = NP_FIRMWARE_SLOT;
        break;
    }
    case NP_V3_OP_TARGET_ENABLE:
    {
        bool enable = request->argument0 != 0U;
        if (!enable)
            flash_engine_release();
        if (!board_target_enable(enable, enable ? request->argument1 : 0U))
        {
            *response_argument = board_target_voltage_mv();
            return NP_V3_STATUS_VOLTAGE_MISMATCH;
        }
        break;
    }
    case NP_V3_OP_GET_TARGET_STATE:
    {
        uint16_t voltage = board_target_voltage_mv();
        payload[0] = board_target_is_enabled() ? 1U : 0U;
        payload[1] = board_target_selected_voltage_mv() == 3300U ? 33U : 18U;
        payload[2] = (uint8_t)voltage;
        payload[3] = (uint8_t)(voltage >> 8);
        size = 4U;
        break;
    }
    case NP_V3_OP_AUTO_PROBE_ID:
    {
        const uint32_t expected_mv = request->argument0;
        const uint32_t id_length = request->argument1 & NP_V3_AUTO_PROBE_LENGTH_MASK;
        const uint32_t probe_mode = request->argument1 >> NP_V3_AUTO_PROBE_MODE_SHIFT;
        const uint16_t measured_mv = board_target_voltage_mv();

        /* This command never changes VIO.  It only accepts the voltage that
         * was explicitly selected by the preceding TARGET_ENABLE command. */
        if ((expected_mv != 1800U && expected_mv != 3300U) || probe_mode > 2U ||
            id_length == 0U || id_length > 16U)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        if (!board_target_is_enabled() ||
            board_target_selected_voltage_mv() != expected_mv ||
            measured_mv + 200U < expected_mv || measured_mv > expected_mv + 200U)
        {
            *response_argument = measured_mv;
            return NP_V3_STATUS_VOLTAGE_MISMATCH;
        }
        size = id_length;
        result = flash_engine_probe_id_generic(payload, size, (uint8_t)probe_mode);
        break;
    }
    case NP_V3_OP_SET_PROFILE:
        if (request->payload_length != sizeof(spi_flash_profile_v3_t))
            return NP_V3_STATUS_BAD_LENGTH;
        result = flash_engine_set_profile((const spi_flash_profile_v3_t *)payload,
                                          request->payload_length);
        if (result == 0)
            *response_argument = flash_engine_frequency_khz();
        break;
    case NP_V3_OP_PROBE_ID:
        size = request->argument0;
        if (size == 0U || size > 16U)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        result = flash_engine_probe_id(payload, size);
        break;
    case NP_V3_OP_READ_SFDP:
        size = request->argument1;
        if (size == 0U || size > NP_AT32_MAX_PAYLOAD)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        result = flash_engine_read_sfdp(request->argument0, payload, size);
        break;
    case NP_V3_OP_USB_BENCHMARK:
        if (request->argument0 == NP_V3_USB_BENCHMARK_DOWNLOAD)
        {
            size = request->argument1;
            if (request->payload_length != 0U || size == 0U || size > NP_AT32_MAX_PAYLOAD)
                return NP_V3_STATUS_INVALID_ARGUMENT;
            for (uint32_t i = 0U; i < size; ++i)
                payload[i] = np_v3_usb_benchmark_byte(i);
            *response_argument = size;
        }
        else if (request->argument0 == NP_V3_USB_BENCHMARK_UPLOAD)
        {
            if (request->payload_length == 0U)
                return NP_V3_STATUS_INVALID_ARGUMENT;
            for (uint32_t i = 0U; i < request->payload_length; ++i)
                if (payload[i] != np_v3_usb_benchmark_byte(i))
                    return NP_V3_STATUS_VERIFY_FAILED;
            *response_argument = request->payload_length;
        }
        else
            return NP_V3_STATUS_INVALID_ARGUMENT;
        break;
    case NP_V3_OP_USB_STREAM_BEGIN:
    {
        const uint32_t stream_mode = request->argument0 & NP_V3_USB_STREAM_MODE_MASK;
        const uint32_t verify_mode = request->argument0 >> NP_V3_USB_STREAM_VERIFY_SHIFT;
        if (request->payload_length != 0U || request->argument1 == 0U ||
            (stream_mode != NP_V3_USB_BENCHMARK_DOWNLOAD &&
             stream_mode != NP_V3_USB_BENCHMARK_UPLOAD) ||
            verify_mode > NP_V3_USB_STREAM_VERIFY_NONE)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        if (usb_stream.phase == USB_STREAM_PENDING || usb_stream.phase == USB_STREAM_ACTIVE ||
            flash_read_stream.phase == USB_STREAM_PENDING ||
            flash_read_stream.phase == USB_STREAM_ACTIVE ||
            flash_write_stream.phase == USB_STREAM_PENDING ||
            flash_write_stream.phase == USB_STREAM_ACTIVE)
            return NP_V3_STATUS_BUSY;
        memset(&usb_stream, 0, sizeof(usb_stream));
        usb_stream.phase = USB_STREAM_PENDING;
        usb_stream.mode = (uint8_t)stream_mode;
        usb_stream.verify_mode = (uint8_t)verify_mode;
        usb_stream.total = request->argument1;
        *response_argument = NP_AT32_MAX_PAYLOAD;
        break;
    }
    case NP_V3_OP_USB_STREAM_STATUS:
        if (request->payload_length != 0U)
            return NP_V3_STATUS_BAD_LENGTH;
        if (usb_stream.phase == USB_STREAM_PENDING || usb_stream.phase == USB_STREAM_ACTIVE)
            return NP_V3_STATUS_BUSY;
        if (usb_stream.phase != USB_STREAM_COMPLETE && usb_stream.phase != USB_STREAM_FAILED)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        *response_argument = usb_stream.transferred;
        usb_stream.clear_after_response = true;
        if (usb_stream.phase == USB_STREAM_FAILED)
            return NP_V3_STATUS_VERIFY_FAILED;
        break;
    case NP_V3_OP_FLASH_READ_STREAM_BEGIN:
    {
        const np_v3_flash_stream_options_t *options = (const np_v3_flash_stream_options_t *)payload;
        uint32_t chunk_size;
        if (request->payload_length != sizeof(*options) || request->argument1 == 0U ||
            options->mode > NP_V3_FLASH_STREAM_RAW || options->flags != 0U ||
            options->reserved[0] != 0U || options->reserved[1] != 0U ||
            (uint64_t)request->argument0 + request->argument1 > (uint64_t)UINT32_MAX + 1U)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        if (usb_stream.phase == USB_STREAM_PENDING || usb_stream.phase == USB_STREAM_ACTIVE ||
            flash_read_stream.phase == USB_STREAM_PENDING ||
            flash_read_stream.phase == USB_STREAM_ACTIVE ||
            flash_write_stream.phase == USB_STREAM_PENDING ||
            flash_write_stream.phase == USB_STREAM_ACTIVE)
            return NP_V3_STATUS_BUSY;
        chunk_size = flash_engine_stream_chunk_size(options->mode == NP_V3_FLASH_STREAM_RAW);
        if (chunk_size == 0U)
            return NP_V3_STATUS_NOT_CONFIGURED;
        memset(&flash_read_stream, 0, sizeof(flash_read_stream));
        flash_read_stream.phase = USB_STREAM_PENDING;
        flash_read_stream.mode = options->mode;
        flash_read_stream.start_address = request->argument0;
        flash_read_stream.total = request->argument1;
        flash_read_stream.chunk_size = chunk_size;
        *response_argument = chunk_size;
        break;
    }
    case NP_V3_OP_FLASH_READ_STREAM_STATUS:
        if (request->payload_length != 0U)
            return NP_V3_STATUS_BAD_LENGTH;
        if (flash_read_stream.phase == USB_STREAM_PENDING ||
            flash_read_stream.phase == USB_STREAM_ACTIVE)
            return NP_V3_STATUS_BUSY;
        if (flash_read_stream.phase != USB_STREAM_COMPLETE &&
            flash_read_stream.phase != USB_STREAM_FAILED)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        *response_argument = flash_read_stream.transferred;
        flash_read_stream.clear_after_response = true;
        if (flash_read_stream.phase == USB_STREAM_FAILED)
            return NP_V3_STATUS_IO_ERROR;
        break;
    case NP_V3_OP_FLASH_WRITE_STREAM_BEGIN:
    {
        const np_v3_flash_stream_options_t *options = (const np_v3_flash_stream_options_t *)payload;
        uint32_t chunk_size;
        if (request->payload_length != sizeof(*options) || request->argument1 == 0U ||
            options->mode > NP_V3_FLASH_STREAM_RAW ||
            (options->flags & ~NP_V3_FLASH_STREAM_F_SKIP_BLANK_PAGES) != 0U ||
            options->reserved[0] != 0U || options->reserved[1] != 0U ||
            (uint64_t)request->argument0 + request->argument1 > (uint64_t)UINT32_MAX + 1U)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        if (usb_stream.phase == USB_STREAM_PENDING || usb_stream.phase == USB_STREAM_ACTIVE ||
            flash_read_stream.phase == USB_STREAM_PENDING ||
            flash_read_stream.phase == USB_STREAM_ACTIVE ||
            flash_write_stream.phase == USB_STREAM_PENDING ||
            flash_write_stream.phase == USB_STREAM_ACTIVE)
            return NP_V3_STATUS_BUSY;
        chunk_size = flash_engine_stream_chunk_size(options->mode == NP_V3_FLASH_STREAM_RAW);
        if (chunk_size == 0U)
            return NP_V3_STATUS_NOT_CONFIGURED;
        memset(&flash_write_stream, 0, sizeof(flash_write_stream));
        flash_write_stream.phase = USB_STREAM_PENDING;
        flash_write_stream.mode = options->mode;
        flash_write_stream.flags = options->flags;
        flash_write_stream.start_address = request->argument0;
        flash_write_stream.total = request->argument1;
        flash_write_stream.chunk_size = chunk_size;
        *response_argument = chunk_size;
        break;
    }
    case NP_V3_OP_FLASH_WRITE_STREAM_STATUS:
        if (request->payload_length != 0U)
            return NP_V3_STATUS_BAD_LENGTH;
        if (flash_write_stream.phase == USB_STREAM_PENDING ||
            flash_write_stream.phase == USB_STREAM_ACTIVE)
            return NP_V3_STATUS_BUSY;
        if (flash_write_stream.phase != USB_STREAM_COMPLETE &&
            flash_write_stream.phase != USB_STREAM_FAILED)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        *response_argument = flash_write_stream.transferred;
        flash_write_stream.clear_after_response = true;
        if (flash_write_stream.phase == USB_STREAM_FAILED)
            return NP_V3_STATUS_IO_ERROR;
        break;
    case NP_V3_OP_SCAN_BAD_BLOCKS:
    {
        uint32_t blocks = 0U;
        result = flash_engine_scan_bad_blocks(payload, NP_AT32_MAX_PAYLOAD, &blocks);
        if (result == 0)
        {
            size = (blocks + 7U) / 8U;
            *response_argument = blocks;
        }
        break;
    }
    case NP_V3_OP_READ:
        size = request->argument1;
        if (size == 0U || size > NP_AT32_MAX_PAYLOAD)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        result = flash_engine_read(request->argument0, payload, size);
        break;
    case NP_V3_OP_PROGRAM:
        if (request->payload_length == 0U)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        result = flash_engine_program(request->argument0, payload, request->payload_length);
        break;
    case NP_V3_OP_READ_RAW:
        size = request->argument1;
        if (size == 0U || size > NP_AT32_MAX_PAYLOAD)
            return NP_V3_STATUS_INVALID_ARGUMENT;
        result = flash_engine_read_raw(request->argument0, payload, size);
        break;
    case NP_V3_OP_PROGRAM_RAW:
        result = flash_engine_program_raw(request->argument0, payload, request->payload_length);
        break;
    case NP_V3_OP_ERASE:
        result = flash_engine_erase(request->argument0, request->argument1);
        break;
    case NP_V3_OP_ABORT:
        flash_engine_abort();
        firmware_update_abort();
        break;
    case NP_V3_OP_RELEASE_FLASH:
        result = flash_engine_release();
        break;
    case NP_V3_OP_REBOOT_BOOTLOADER:
        return NP_V3_STATUS_UNSUPPORTED;
    case NP_V3_OP_VERIFY:
        return NP_V3_STATUS_UNSUPPORTED;
    case NP_V3_OP_FW_BEGIN:
        if (request->payload_length != sizeof(np_v3_firmware_manifest_t))
            return NP_V3_STATUS_BAD_LENGTH;
        result = firmware_update_begin((const np_v3_firmware_manifest_t *)payload) ? 0 : -1;
        break;
    case NP_V3_OP_FW_DATA:
        result = firmware_update_write(request->argument0, payload, request->payload_length,
                                       response_argument)
                     ? 0
                     : -1;
        break;
    case NP_V3_OP_FW_COMMIT:
        if (request->payload_length != 0U)
            return NP_V3_STATUS_BAD_LENGTH;
        result = firmware_update_commit() ? 0 : -1;
        if (result == 0)
            reset_after_response = true;
        break;
    case NP_V3_OP_FW_CONFIRM:
        result = boot_control_confirm_running(NP_FIRMWARE_SLOT) ? 0 : -1;
        break;
    default:
        return NP_V3_STATUS_UNSUPPORTED;
    }

    if (result != 0)
    {
        /* Positive flash-engine fault codes travel in argument1; legacy -1
         * collapses to GENERIC so old call sites still report something. */
        *response_argument =
            result > 0 ? (uint32_t)result : (uint32_t)NP_FLASH_FAULT_GENERIC;
        return NP_V3_STATUS_IO_ERROR;
    }
    *response_size = size;
    return NP_V3_STATUS_OK;
}

static void build_response(np_v3_header_t request, enum np_v3_status status, uint32_t payload_size,
                           uint32_t argument)
{
    np_v3_header_t *response = (np_v3_header_t *)frame;

    memset(response, 0, sizeof(*response));
    response->magic = NP_V3_MAGIC;
    response->version = NP_V3_VERSION;
    response->header_size = NP_V3_HEADER_SIZE;
    response->opcode = request.opcode;
    response->flags = NP_V3_F_RESPONSE;
    response->sequence = request.sequence;
    response->argument0 = status;
    response->argument1 = argument;
    response->payload_length = payload_size;
    response->payload_crc32 =
        payload_size ? np_v3_crc32(&frame[NP_V3_HEADER_SIZE], payload_size) : 0U;
    response->header_crc32 = np_v3_header_crc32(response);
    expected = NP_V3_HEADER_SIZE + payload_size;
}

static uint32_t stream_next_size(void)
{
    uint32_t remaining = usb_stream.total - usb_stream.transferred;
    return remaining < NP_AT32_MAX_PAYLOAD ? remaining : NP_AT32_MAX_PAYLOAD;
}

static void fill_usb_benchmark_buffer(uint8_t *buffer, uint32_t size)
{
    uint32_t offset = 0U;
    while (offset < size)
    {
        uint32_t chunk = size - offset;
        if (chunk > sizeof(usb_stream_pattern_words))
            chunk = sizeof(usb_stream_pattern_words);
        memcpy(&buffer[offset], usb_stream_pattern_words, chunk);
        offset += chunk;
    }
}

/* Hand buffers to the USB class for as long as it has room.  The benchmark
 * pattern repeats every 256 bytes and every chunk starts on a multiple of
 * that, so both frames hold byte-identical payloads for the whole stream and
 * can be resubmitted without ever being rewritten.  Keeping a transfer queued
 * behind the active one means the IN-complete interrupt always has something
 * to start, so the endpoint never falls back to NAKing the host. */
static void queue_usb_download(void)
{
    while (usb_stream.queued < usb_stream.total)
    {
        uint32_t size = usb_stream.total - usb_stream.queued;
        if (size > NP_AT32_MAX_PAYLOAD)
            size = NP_AT32_MAX_PAYLOAD;
        if (usb_device_transmit(frames[usb_stream.tx_buffer], size) != 0)
            return; /* Queue is full; the next poll picks up where this left off. */
        usb_stream.tx_buffer ^= 1U;
        usb_stream.queued += size;
    }
}

static void arm_protocol_receive(void)
{
    reset_receive();
    /* The AT32 OTG DMA driver derives the received byte count from the
     * programmed transfer length.  Pass the packet-rounded storage size so
     * short 32-byte command frames cannot underflow that calculation. */
    if (usb_device_prepare_receive(frame, FRAME_STORAGE_CAPACITY) != 0)
        state = RX_HEADER;
}

static void finish_usb_stream(void)
{
    if (usb_stream.mode == NP_V3_USB_BENCHMARK_UPLOAD)
        usb_device_cancel_stream_receive();
    usb_stream.phase = usb_stream.verify_failed ? USB_STREAM_FAILED : USB_STREAM_COMPLETE;
    state = RX_HEADER;
    /* The other buffer is never the just-completed DMA buffer. */
    active_buffer = usb_stream.rx_buffer ^ 1U;
    arm_protocol_receive();
}

static void start_usb_stream(void)
{
    active_buffer ^= 1U;
    usb_stream.phase = USB_STREAM_ACTIVE;
    usb_stream.transferred = 0U;
    usb_stream.queued = 0U;
    usb_stream.tx_buffer = 0U;
    if (usb_stream.mode == NP_V3_USB_BENCHMARK_DOWNLOAD)
    {
        state = STREAM_DOWNLOAD;
        usb_stream.tx_base = usb_device_transmitted_bytes();
        fill_usb_benchmark_buffer(frames[0], NP_AT32_MAX_PAYLOAD);
        fill_usb_benchmark_buffer(frames[1], NP_AT32_MAX_PAYLOAD);
        queue_usb_download();
        if (usb_stream.queued == 0U)
        {
            usb_stream.verify_failed = true;
            finish_usb_stream();
        }
    }
    else
    {
        usb_stream.rx_buffer = 0U;
        state = STREAM_UPLOAD;
        if (usb_device_prepare_stream_receive(frames[0], frames[1], usb_stream.total,
                                              NP_AT32_MAX_PAYLOAD,
                                              usb_stream.verify_mode == NP_V3_USB_STREAM_VERIFY_NONE) !=
            0)
        {
            usb_stream.verify_failed = true;
            finish_usb_stream();
        }
    }
}

static void receive_usb_stream(const uint8_t *data, uint32_t size)
{
    const uint32_t base = usb_stream.transferred;
    const uint8_t completed_buffer = data == frames[0] ? 0U : (data == frames[1] ? 1U : 0xffU);
    const uint32_t expected_size = stream_next_size();

    if (size != expected_size || completed_buffer > 1U)
        usb_stream.verify_failed = true;
    if (size > usb_stream.total - usb_stream.transferred)
        size = usb_stream.total - usb_stream.transferred;
    usb_stream.transferred += size;

    if (usb_stream.verify_mode == NP_V3_USB_STREAM_VERIFY_FULL)
    {
        const uint32_t *words = (const uint32_t *)data;
        const uint32_t word_count = size / sizeof(uint32_t);
        uint32_t pattern_word = (base & 0xffU) / sizeof(uint32_t);
        uint32_t i;
        for (i = 0U; i < word_count; ++i)
        {
            if (words[i] != usb_stream_pattern_words[pattern_word])
            {
                usb_stream.verify_failed = true;
                break;
            }
            pattern_word = (pattern_word + 1U) & 63U;
        }
        for (i = word_count * sizeof(uint32_t); !usb_stream.verify_failed && i < size; ++i)
            if (data[i] != np_v3_usb_benchmark_byte(base + i))
                usb_stream.verify_failed = true;
    }
    if (usb_stream.transferred >= usb_stream.total)
    {
        usb_stream.rx_buffer = completed_buffer <= 1U ? completed_buffer : 0U;
        finish_usb_stream();
    }
}

static void start_flash_read_stream(void)
{
    active_buffer ^= 1U;
    flash_read_stream.phase = USB_STREAM_ACTIVE;
    flash_read_stream.next_buffer = active_buffer;
    flash_read_stream.prepared = 0U;
    flash_read_stream.transferred = 0U;
    flash_read_stream.tx_batch_count = 0U;
    flash_read_stream.tx_batch_active = false;
    flash_read_stream.tx_batch_size = 0U;
    state = STREAM_FLASH_READ;
}

static void finish_flash_read_stream(void)
{
    flash_read_stream.phase =
        flash_read_stream.read_failed ? USB_STREAM_FAILED : USB_STREAM_COMPLETE;
    state = RX_HEADER;
    /* Both USB IN DMA and QSPI DMA are idle here. Receive the status request
     * into a buffer that is no longer owned by either engine. */
    active_buffer = flash_read_stream.next_buffer;
    finish_led_operation(!flash_read_stream.read_failed);
    arm_protocol_receive();
}

static void complete_flash_read_usb_tx(void)
{
    if (!flash_read_stream.tx_batch_active || !usb_device_tx_idle())
        return;
    flash_read_stream.transferred += flash_read_stream.tx_batch_size;
    flash_read_stream.tx_batch_size = 0U;
    flash_read_stream.tx_batch_count = 0U;
    flash_read_stream.tx_batch_active = false;
    if (flash_read_stream.transferred >= flash_read_stream.total &&
        flash_read_stream.prepared >= flash_read_stream.total && !flash_read_stream.buffer_ready)
        finish_flash_read_stream();
}

static void prepare_flash_read_buffer(void)
{
    uint8_t *data;
    uint32_t size;
    int result = 0;

    if (state != STREAM_FLASH_READ || flash_read_stream.buffer_ready ||
        flash_read_stream.prepared >= flash_read_stream.total)
        return;
    size = flash_read_stream.total - flash_read_stream.prepared;
    if (size > flash_read_stream.chunk_size)
        size = flash_read_stream.chunk_size;
    flash_read_stream.ready_buffer = flash_read_stream.next_buffer;
    flash_read_stream.next_buffer ^= 1U;
    data = frames[flash_read_stream.ready_buffer];

    if (!flash_read_stream.read_failed)
    {
        const uint32_t address = flash_read_stream.start_address + flash_read_stream.prepared;
        result = flash_read_stream.mode == NP_V3_FLASH_STREAM_RAW
                     ? flash_engine_read_raw(address, data, size)
                     : flash_engine_read(address, data, size);
        if (result != 0)
            flash_read_stream.read_failed = true;
    }
    /* A raw USB stream has a fixed byte count.  Pad after a flash error so
     * the host can drain the stream and obtain the real error from STATUS
     * instead of hanging forever in WinUSB. */
    if (flash_read_stream.read_failed)
        memset(data, 0xff, size);

    flash_read_stream.ready_size = size;
    flash_read_stream.prepared += size;
    flash_read_stream.buffer_ready = true;
}

static void transmit_flash_read_buffer(void)
{
    if (state != STREAM_FLASH_READ ||
        flash_read_stream.tx_batch_count >= USB_DEVICE_TX_QUEUE_DEPTH ||
        !flash_read_stream.buffer_ready)
        return;
    if (usb_device_transmit(frames[flash_read_stream.ready_buffer], flash_read_stream.ready_size) !=
        0)
    {
        flash_read_stream.read_failed = true;
        return;
    }
    flash_read_stream.tx_batch_size += flash_read_stream.ready_size;
    ++flash_read_stream.tx_batch_count;
    flash_read_stream.tx_batch_active = true;
    flash_read_stream.buffer_ready = false;
}

static void poll_flash_read_stream(void)
{
    /* Keep both SRAM buffers in flight. QSPI fills one buffer while USB
     * transmits the other, and the USB class submits the queued second
     * buffer directly from its IN-complete interrupt. */
    complete_flash_read_usb_tx();
    if (state != STREAM_FLASH_READ)
        return;
    for (uint8_t i = 0U; i < USB_DEVICE_TX_QUEUE_DEPTH; ++i)
    {
        if (flash_read_stream.tx_batch_count >= USB_DEVICE_TX_QUEUE_DEPTH)
            break;
        prepare_flash_read_buffer();
        if (!flash_read_stream.buffer_ready)
            break;
        transmit_flash_read_buffer();
    }
}

static void finish_flash_write_stream(void)
{
    usb_device_cancel_stream_receive();
    flash_write_stream.phase =
        flash_write_stream.write_failed ? USB_STREAM_FAILED : USB_STREAM_COMPLETE;
    state = RX_HEADER;
    active_buffer = flash_write_stream.rx_buffer ^ 1U;
    finish_led_operation(!flash_write_stream.write_failed);
    arm_protocol_receive();
}

static void start_flash_write_stream(void)
{
    active_buffer ^= 1U;
    flash_write_stream.phase = USB_STREAM_ACTIVE;
    flash_write_stream.transferred = 0U;
    flash_write_stream.rx_buffer = 0U;
    state = STREAM_FLASH_WRITE;
    if (usb_device_prepare_stream_receive(frames[0], frames[1], flash_write_stream.total,
                                          flash_write_stream.chunk_size, true) != 0)
    {
        flash_write_stream.write_failed = true;
        finish_flash_write_stream();
    }
}

static void receive_flash_write_stream(const uint8_t *data, uint32_t size)
{
    const uint8_t completed_buffer = data == frames[0] ? 0U : (data == frames[1] ? 1U : 0xffU);
    uint32_t expected_size = flash_write_stream.total - flash_write_stream.transferred;

    if (expected_size > flash_write_stream.chunk_size)
        expected_size = flash_write_stream.chunk_size;
    if (size != expected_size || completed_buffer > 1U)
        flash_write_stream.write_failed = true;
    if (!flash_write_stream.write_failed)
    {
        const uint32_t address = flash_write_stream.start_address + flash_write_stream.transferred;
        const int result = flash_engine_program_stream(
            address, data, size, flash_write_stream.mode == NP_V3_FLASH_STREAM_RAW,
            (flash_write_stream.flags & NP_V3_FLASH_STREAM_F_SKIP_BLANK_PAGES) != 0U);
        if (result != 0)
            flash_write_stream.write_failed = true;
    }
    /* Count the scheduled bytes even after an error.  The remaining host OUT
     * stream is deliberately drained before STATUS reports the failure. */
    flash_write_stream.transferred += expected_size;
    if (completed_buffer <= 1U)
        flash_write_stream.rx_buffer = completed_buffer;
    if (flash_write_stream.transferred >= flash_write_stream.total)
        finish_flash_write_stream();
}

void usb_device_receive_callback(const uint8_t *data, uint32_t size)
{
    if (state == STREAM_UPLOAD && usb_stream.phase == USB_STREAM_ACTIVE)
        receive_usb_stream(data, size);
    else if (state == STREAM_FLASH_WRITE && flash_write_stream.phase == USB_STREAM_ACTIVE)
        receive_flash_write_stream(data, size);
    else
        protocol_engine_receive(data, size);
}

void protocol_engine_poll(void)
{
    if (state == RX_READY)
    {
        np_v3_header_t request;
        enum np_v3_status status;
        uint32_t payload_size = 0U;
        uint32_t argument = 0U;
        bool led_command;
        bool led_deferred;

        memcpy(&request, frame, sizeof(request));
        led_command = led_operation_command(request.opcode);
        led_deferred = led_operation_deferred(request.opcode);
        if (led_command && !led_operation_active)
        {
            board_led_operation_start();
            led_operation_active = true;
        }
        status = validate(&request);
        if (status == NP_V3_STATUS_OK)
            status = handle_command(&request, &payload_size, &argument);
        if (status != NP_V3_STATUS_OK)
            payload_size = 0U;
        if (led_command && (!led_deferred || status != NP_V3_STATUS_OK))
            finish_led_operation(status == NP_V3_STATUS_OK);
        build_response(request, status, payload_size, argument);
        state = TX_PENDING;
    }
    if (state == TX_PENDING && usb_device_transmit(frame, expected) == 0)
        state = TX_WAIT;
    if (state == TX_WAIT && usb_device_tx_idle())
    {
        if (usb_stream.phase == USB_STREAM_PENDING)
            start_usb_stream();
        else if (flash_read_stream.phase == USB_STREAM_PENDING)
            start_flash_read_stream();
        else if (flash_write_stream.phase == USB_STREAM_PENDING)
            start_flash_write_stream();
        else
        {
            active_buffer ^= 1U;
            if (usb_stream.clear_after_response)
                memset(&usb_stream, 0, sizeof(usb_stream));
            if (flash_read_stream.clear_after_response)
                memset(&flash_read_stream, 0, sizeof(flash_read_stream));
            if (flash_write_stream.clear_after_response)
                memset(&flash_write_stream, 0, sizeof(flash_write_stream));
            arm_protocol_receive();
        }
        if (reset_after_response)
        {
            reset_after_response = false;
            board_delay_ms(20U);
            NVIC_SystemReset();
        }
    }
    if (state == STREAM_DOWNLOAD)
    {
        queue_usb_download();
        usb_stream.transferred = usb_device_transmitted_bytes() - usb_stream.tx_base;
        if (usb_stream.transferred >= usb_stream.total)
        {
            /* Every queued transfer has been retired, so both frames are free
             * and either one can receive the follow-up status request. */
            usb_stream.rx_buffer = active_buffer;
            finish_usb_stream();
        }
    }
    if (state == STREAM_FLASH_READ)
        poll_flash_read_stream();
}

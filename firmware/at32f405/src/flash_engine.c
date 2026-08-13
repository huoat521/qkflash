#include "flash_engine.h"
#include "board.h"
#include "np_protocol_v3.h"
#include "qspi_mem.h"
#include <stdbool.h>
#include <string.h>

static spi_flash_profile_v3_t active;
static bool configured;
static volatile bool abort_requested;
static uint8_t selected_target = 0xffU;

static bool op_valid(const spi_mem_op_profile_v3_t *op, bool optional)
{
    if (!(op->flags & SPI_MEM_OP_F_VALID))
        return optional;
    if (op->instruction_width != SPI_MEM_BUS_1 && op->instruction_width != SPI_MEM_BUS_2 &&
        op->instruction_width != SPI_MEM_BUS_4)
        return false;
    if (op->address_nbytes > 4U || op->dummy_cycles > 31U)
        return false;
    if (op->address_nbytes && op->address_width != SPI_MEM_BUS_1 &&
        op->address_width != SPI_MEM_BUS_2 && op->address_width != SPI_MEM_BUS_4)
        return false;
    return true;
}

static int exec(const spi_mem_op_profile_v3_t *format, uint32_t address,
                enum qspi_mem_direction direction, void *data, uint32_t size, uint32_t timeout_ms)
{
    qspi_mem_op_t op;

    if (abort_requested)
        return -1;
    op.format = *format;
    op.address = address;
    op.direction = direction;
    op.data = data;
    op.data_length = size;
    return qspi_mem_exec(&op, timeout_ms);
}

static int command(const spi_mem_op_profile_v3_t *format)
{
    if (!(format->flags & SPI_MEM_OP_F_VALID))
        return 0;
    return exec(format, 0U, QSPI_MEM_NO_DATA, NULL, 0U, 100U);
}

static int command_with_value(const spi_mem_op_profile_v3_t *format, uint32_t address,
                              uint8_t value)
{
    if (!(format->flags & SPI_MEM_OP_F_VALID))
        return 0;
    if (format->data_width == SPI_MEM_BUS_NONE)
        return exec(format, address, QSPI_MEM_NO_DATA, NULL, 0U, 100U);
    return exec(format, address, QSPI_MEM_DATA_OUT, &value, 1U, 100U);
}

static int select_target_number(uint8_t target)
{
    uint8_t value;

    if (target == selected_target)
        return 0;
    value = (uint8_t)(target << active.target_select_data_shift);
    if (command_with_value(&active.target_select, active.target_select_address, value) != 0)
        return -1;
    selected_target = target;
    return 0;
}

static int write_enable(void)
{
    return command(&active.write_enable);
}

static int read_status(uint8_t *status)
{
    uint32_t address = active.kind == SPI_FLASH_KIND_NAND ? active.status_feature_addr : 0U;
    return exec(&active.get_feature, address, QSPI_MEM_DATA_IN, status, 1U, 100U);
}

static int read_feature(uint8_t address, uint8_t *value)
{
    return exec(&active.get_feature, address, QSPI_MEM_DATA_IN, value, 1U, 100U);
}

static int write_feature(uint8_t address, uint8_t value)
{
    if (!(active.set_feature.flags & SPI_MEM_OP_F_VALID))
        return -1;
    return exec(&active.set_feature, address, QSPI_MEM_DATA_OUT, &value, 1U, 100U);
}

static int wait_ready(uint32_t timeout_us, uint8_t *final_status)
{
    uint32_t start = board_millis();
    uint32_t timeout_ms = (timeout_us + 999U) / 1000U;
    uint8_t status;
    uint8_t target_count = active.kind == SPI_FLASH_KIND_NOR && active.target_count > 1U &&
                                   (active.target_select.flags & SPI_MEM_OP_F_VALID)
                               ? active.target_count
                               : 1U;

    if (timeout_ms == 0U)
        timeout_ms = 1U;

    /* AT32F405 QSPI can repeat a status command in hardware until one
     * configured Busy bit becomes zero.  Use that path for the normal
     * active-high, single-bit Busy convention.  Keep the software loop as
     * a compatibility fallback for profiles with another polarity/match. */
    if (active.busy_match == active.busy_mask && active.busy_mask != 0U &&
        (active.busy_mask & (uint8_t)(active.busy_mask - 1U)) == 0U)
    {
        uint32_t status_address =
            active.kind == SPI_FLASH_KIND_NAND ? active.status_feature_addr : 0U;

        for (uint8_t target = 0U; target < target_count; ++target)
        {
            if (abort_requested || (target_count > 1U && select_target_number(target) != 0) ||
                qspi_mem_wait_ready(&active.get_feature, status_address, active.busy_mask,
                                    timeout_ms, &status) != 0)
                return -1;
            if ((active.program_fail_mask && (status & active.program_fail_mask)) ||
                (active.erase_fail_mask && (status & active.erase_fail_mask)))
                return -1;
        }
        if (final_status != NULL)
            *final_status = status;
        return 0;
    }

    do
    {
        bool all_ready = true;
        for (uint8_t target = 0U; target < target_count; ++target)
        {
            if (abort_requested || (target_count > 1U && select_target_number(target) != 0) ||
                read_status(&status) != 0)
                return -1;
            if ((status & active.busy_mask) == active.busy_match)
                all_ready = false;
            else if ((active.program_fail_mask && (status & active.program_fail_mask)) ||
                     (active.erase_fail_mask && (status & active.erase_fail_mask)))
                return -1;
        }
        if (all_ready)
        {
            if (final_status != NULL)
                *final_status = status;
            return 0;
        }
    } while ((board_millis() - start) <= timeout_ms);
    qspi_mem_abort();
    return -1;
}

static int reset_flash(void)
{
    if (command(&active.reset_enable) != 0 || command(&active.reset) != 0)
        return -1;
    if (active.kind == SPI_FLASH_KIND_NAND)
        return wait_ready(active.page_read_timeout_us, NULL);
    board_delay_ms(1U);
    return 0;
}

static int configure_flash(void)
{
    uint8_t value;

    if (active.kind == SPI_FLASH_KIND_NAND)
    {
        if ((active.flags & SPI_FLASH_PROFILE_F_UNLOCK) &&
            write_feature(active.block_lock_feature_addr, 0U) != 0)
            return -1;

        if (active.ecc_enable_mask &&
            (active.flags & (SPI_FLASH_PROFILE_F_ECC_DEFAULT | SPI_FLASH_PROFILE_F_ECC_DISABLE)))
        {
            if (read_feature(active.config_feature_addr, &value) != 0)
                return -1;
            if (active.flags & SPI_FLASH_PROFILE_F_ECC_DISABLE)
                value &= (uint8_t)~active.ecc_enable_mask;
            else
                value |= active.ecc_enable_mask;
            if (write_feature(active.config_feature_addr, value) != 0)
                return -1;
        }
        /* Winbond/GigaDevice-style B0h config: BUF (bit3) selects buffer read.
         * Some densities power up in continuous read (BUF=0), which ignores
         * column addressing and makes OOB/BBM reads unusable. */
        if (active.config_feature_addr == 0xb0U && active.spare_size != 0U)
        {
            if (read_feature(active.config_feature_addr, &value) != 0)
                return -1;
            if ((value & 0x08U) == 0U)
            {
                value |= 0x08U;
                if (write_feature(active.config_feature_addr, value) != 0)
                    return -1;
            }
        }
        if (active.quad_enable_mask)
        {
            if (read_feature(active.config_feature_addr, &value) != 0)
                return -1;
            value = (uint8_t)((value & ~active.quad_enable_mask) |
                              (active.quad_enable_value & active.quad_enable_mask));
            if (write_feature(active.config_feature_addr, value) != 0)
                return -1;
        }
        if ((active.flags & SPI_FLASH_PROFILE_F_RANDOMIZER) && active.randomizer_enable_mask)
        {
            if (read_feature(active.randomizer_feature_addr, &value) != 0)
                return -1;
            value = (uint8_t)((value & ~active.randomizer_enable_mask) |
                              (active.randomizer_enable_value & active.randomizer_enable_mask));
            if (write_feature(active.randomizer_feature_addr, value) != 0)
                return -1;
        }
    }
    else if ((active.flags & SPI_FLASH_PROFILE_F_NOR_UNLOCK_SR) && active.nor_unlock_status_mask)
    {
        if (read_status(&value) != 0)
            return -1;
        value &= (uint8_t)~active.nor_unlock_status_mask;
        if (write_enable() != 0 || command_with_value(&active.set_feature, 0U, value) != 0 ||
            wait_ready(100000U, NULL) != 0)
            return -1;
    }
    if (active.init_command.flags & SPI_MEM_OP_F_VALID)
    {
        if ((active.flags & SPI_FLASH_PROFILE_F_INIT_COMMAND_WREN) && write_enable() != 0)
            return -1;
        if (command_with_value(&active.init_command, 0U, active.init_command_value) != 0)
            return -1;
    }
    if ((active.flags & SPI_FLASH_PROFILE_F_ENTER_4B) &&
        active.enter_4byte.flags & SPI_MEM_OP_F_VALID)
    {
        if ((active.flags & SPI_FLASH_PROFILE_F_ENTER_4B_WREN) && write_enable() != 0)
            return -1;
        if (command(&active.enter_4byte) != 0)
            return -1;
    }
    return 0;
}

int flash_engine_release(void)
{
    int result = 0;

    if (configured && (active.flags & SPI_FLASH_PROFILE_F_ENTER_4B) &&
        (active.exit_4byte.flags & SPI_MEM_OP_F_VALID))
    {
        if ((active.flags & SPI_FLASH_PROFILE_F_ENTER_4B_WREN) && write_enable() != 0)
            result = -1;
        if (command(&active.exit_4byte) != 0)
            result = -1;
    }
    qspi_mem_deinit();
    configured = false;
    selected_target = 0xffU;
    return result;
}

int flash_engine_set_profile(const spi_flash_profile_v3_t *profile, uint32_t size)
{
    uint32_t crc;

    flash_engine_release();
    abort_requested = false;
    if (profile == NULL || size != sizeof(*profile) ||
        profile->magic != SPI_FLASH_PROFILE_V3_MAGIC ||
        profile->version != SPI_FLASH_PROFILE_V3_VERSION || profile->size != sizeof(*profile) ||
        profile->kind > SPI_FLASH_KIND_DATAFLASH ||
        (profile->spi_mode != 0U && profile->spi_mode != 3U) || profile->max_freq_khz == 0U ||
        profile->page_size == 0U || profile->busy_mask == 0U ||
        !op_valid(&profile->read_id, false) || !op_valid(&profile->reset_enable, true) ||
        !op_valid(&profile->reset, true) || !op_valid(&profile->write_enable, true) ||
        !op_valid(&profile->read, false) ||
        !op_valid(&profile->page_read, profile->kind != SPI_FLASH_KIND_NAND) ||
        !op_valid(&profile->program_load, false) ||
        !op_valid(&profile->program_execute, profile->kind != SPI_FLASH_KIND_NAND) ||
        !op_valid(&profile->erase, (profile->flags & SPI_FLASH_PROFILE_F_NO_ERASE) != 0U) ||
        !op_valid(&profile->get_feature, false) || !op_valid(&profile->set_feature, true) ||
        !op_valid(&profile->enter_4byte, true) || !op_valid(&profile->exit_4byte, true) ||
        !op_valid(&profile->target_select, true) || !op_valid(&profile->init_command, true) ||
        profile->erase_type_count > SPI_FLASH_MAX_ERASE_TYPES ||
        ((profile->flags & (SPI_FLASH_PROFILE_F_UNLOCK | SPI_FLASH_PROFILE_F_ECC_DEFAULT |
                            SPI_FLASH_PROFILE_F_ECC_DISABLE)) &&
         profile->kind == SPI_FLASH_KIND_NAND &&
         !(profile->set_feature.flags & SPI_MEM_OP_F_VALID)))
        return NP_FLASH_FAULT_PROFILE;

    crc = np_v3_crc32(profile, sizeof(*profile) - sizeof(uint32_t));
    if (crc != profile->profile_crc32)
        return NP_FLASH_FAULT_PROFILE;

    memcpy(&active, profile, sizeof(active));
    qspi_mem_deinit();
    if (qspi_mem_init(active.max_freq_khz, active.spi_mode) != 0)
        return NP_FLASH_FAULT_QSPI;
    if (reset_flash() != 0)
        return NP_FLASH_FAULT_RESET;
    if (configure_flash() != 0)
        return NP_FLASH_FAULT_FEATURE;
    configured = true;
    return 0;
}

uint32_t flash_engine_frequency_khz(void)
{
    return configured ? qspi_mem_frequency_khz() : 0U;
}

int flash_engine_probe_id(uint8_t *id, uint32_t size)
{
    if (!configured || !board_target_is_enabled() || id == NULL || size == 0U ||
        size > active.id_length)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    memset(id, 0xff, size);
    return exec(&active.read_id, 0U, QSPI_MEM_DATA_IN, id, size, 100U) == 0
               ? 0
               : NP_FLASH_FAULT_PROBE;
}

int flash_engine_probe_id_generic(uint8_t *id, uint32_t size, uint8_t mode)
{
    spi_mem_op_profile_v3_t operation = {0};
    qspi_mem_op_t op;
    int result;

    /* Automatic detection is deliberately conservative: no write-enable, no
     * Quad mode and no erase/program command.  Drop any previous chip profile
     * first — after a USB re-enumerate the host may think flash is idle while
     * this side still has a profile loaded, which used to make every detect
     * return IO_ERROR.  The host selects VIO before entering this function. */
    if (!board_target_is_enabled() || id == NULL || size == 0U || size > 16U || mode > 2U)
        return NP_FLASH_FAULT_GENERIC;
    flash_engine_release();

    operation.opcode = 0x9fU; /* JEDEC Read ID */
    operation.instruction_width = SPI_MEM_BUS_1;
    if (mode == 1U)
    {
        operation.address_width = SPI_MEM_BUS_1;
        operation.address_nbytes = 1U;
    }
    else if (mode == 2U)
    {
        operation.dummy_cycles = 8U;
    }
    operation.data_width = SPI_MEM_BUS_1;
    operation.flags = SPI_MEM_OP_F_VALID;
    if (qspi_mem_init(1000U, 0U) != 0)
        return NP_FLASH_FAULT_QSPI;

    memset(id, 0xff, size);
    op.format = operation;
    op.address = 0U;
    op.direction = QSPI_MEM_DATA_IN;
    op.data = id;
    op.data_length = size;
    result = qspi_mem_exec(&op, 100U);
    qspi_mem_deinit();
    return result == 0 ? 0 : NP_FLASH_FAULT_PROBE;
}

int flash_engine_read_sfdp(uint32_t address, uint8_t *data, uint32_t size)
{
    spi_mem_op_profile_v3_t operation = {0};
    int result;

    if (!board_target_is_enabled() || data == NULL || size == 0U)
        return NP_FLASH_FAULT_GENERIC;
    flash_engine_release();
    operation.opcode = 0x5aU;
    operation.instruction_width = SPI_MEM_BUS_1;
    operation.address_width = SPI_MEM_BUS_1;
    operation.data_width = SPI_MEM_BUS_1;
    operation.address_nbytes = 3U;
    operation.dummy_cycles = 8U;
    operation.flags = SPI_MEM_OP_F_VALID;
    if (qspi_mem_init(10000U, 0U) != 0)
        return NP_FLASH_FAULT_QSPI;
    result = exec(&operation, address, QSPI_MEM_DATA_IN, data, size, 1000U);
    return result == 0 ? 0 : NP_FLASH_FAULT_DATA;
}

static int select_nand_target(uint32_t *page)
{
    uint8_t target;

    if (active.target_count <= 1U || active.pages_per_target == 0U)
        return 0;
    target = (uint8_t)(*page / active.pages_per_target);
    if (target >= active.target_count)
        return -1;
    *page %= active.pages_per_target;
    if (target == selected_target)
        return 0;
    if (select_target_number(target) != 0)
        return -1;
    return 0;
}


int flash_engine_scan_bad_blocks(uint8_t *bitmap, uint32_t bitmap_size, uint32_t *block_count)
{
    uint32_t required;
    /* AT32 QSPI PIO waits on RXFIFORDY with a 32-byte FIFO threshold; a
     * 1-byte 1-4-4 cache read times out as IO_ERROR. Always fetch a
     * DMA-sized burst and use the first returned byte as the mark. */
    uint8_t mark_buf[32] __attribute__((aligned(4)));

    if (!configured || !board_target_is_enabled() || active.kind != SPI_FLASH_KIND_NAND ||
        bitmap == NULL || block_count == NULL || active.pages_per_block == 0U ||
        active.block_count == 0U || active.spare_size == 0U)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    required = (active.block_count + 7U) / 8U;
    if (bitmap_size < required)
        return NP_FLASH_FAULT_GENERIC;
    memset(bitmap, 0, required);
    abort_requested = false;
    for (uint32_t block = 0U; block < active.block_count; ++block)
    {
        bool bad = false;
        uint32_t first_page = block * active.pages_per_block;
        for (uint32_t page_offset = 0U; page_offset < 2U; ++page_offset)
        {
            uint32_t page = first_page + page_offset;
            memset(mark_buf, 0xff, sizeof(mark_buf));
            if (select_nand_target(&page) != 0 ||
                exec(&active.page_read, page, QSPI_MEM_NO_DATA, NULL, 0U, 100U) != 0)
                return NP_FLASH_FAULT_PAGE_READ;
            if (wait_ready(active.page_read_timeout_us, NULL) != 0)
                return NP_FLASH_FAULT_BUSY_WAIT;
            if (exec(&active.read, active.page_size + active.bad_block_mark_offset,
                     QSPI_MEM_DATA_IN, mark_buf, sizeof(mark_buf), 100U) != 0)
                return NP_FLASH_FAULT_BAD_BLOCK_SCAN;
            if (mark_buf[0] != 0xffU)
            {
                bad = true;
                break;
            }
        }
        if (bad)
            bitmap[block / 8U] |= (uint8_t)(1U << (block % 8U));
    }
    *block_count = active.block_count;
    return 0;
}

static int read_nor(uint32_t address, uint8_t *data, uint32_t size)
{
    return exec(&active.read, address, QSPI_MEM_DATA_IN, data, size, 5000U);
}

static int read_nand(uint32_t address, uint8_t *data, uint32_t size)
{
    while (size != 0U)
    {
        uint32_t page = address / active.page_size;
        uint32_t column = address % active.page_size;
        uint32_t chunk = active.page_size - column;
        if (chunk > size)
            chunk = size;
        /* Do not abort on on-die ECC uncorrectable status.  Programmer tools
         * must still return the page when it was written with ECC-E=0 or with
         * host-side ECC; treating that as IO_ERROR made ECC-on a dead end. */
        if (select_nand_target(&page) != 0 ||
            exec(&active.page_read, page, QSPI_MEM_NO_DATA, NULL, 0U, 100U) != 0)
            return NP_FLASH_FAULT_PAGE_READ;
        if (wait_ready(active.page_read_timeout_us, NULL) != 0)
            return NP_FLASH_FAULT_BUSY_WAIT;
        if (exec(&active.read, column, QSPI_MEM_DATA_IN, data, chunk, 5000U) != 0)
            return NP_FLASH_FAULT_DATA;
        address += chunk;
        data += chunk;
        size -= chunk;
    }
    return 0;
}

int flash_engine_read(uint32_t address, uint8_t *data, uint32_t size)
{
    int result;

    abort_requested = false;
    if (!configured || !board_target_is_enabled() || data == NULL || size == 0U ||
        (uint64_t)address + size > active.capacity_bytes)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    if (active.kind == SPI_FLASH_KIND_NAND)
        return read_nand(address, data, size);
    result = read_nor(address, data, size);
    return result == 0 ? 0 : NP_FLASH_FAULT_DATA;
}

uint32_t flash_engine_stream_chunk_size(bool raw)
{
    uint32_t unit;
    uint32_t size;

    if (!configured)
        return 0U;
    unit = active.page_size;
    if (raw)
    {
        if (active.kind != SPI_FLASH_KIND_NAND || active.spare_size == 0U)
            return 0U;
        unit += active.spare_size;
    }
    if (unit == 0U || unit > NP_AT32_MAX_PAYLOAD)
        return 0U;
    size = NP_AT32_MAX_PAYLOAD - (NP_AT32_MAX_PAYLOAD % unit);
    return size != 0U ? size : unit;
}

int flash_engine_read_raw(uint32_t address, uint8_t *data, uint32_t size)
{
    uint32_t extended_page = active.page_size + active.spare_size;
    uint64_t extended_capacity =
        (uint64_t)active.block_count * active.pages_per_block * extended_page;

    abort_requested = false;
    if (!configured || !board_target_is_enabled() || data == NULL ||
        active.kind != SPI_FLASH_KIND_NAND || active.spare_size == 0U || size == 0U ||
        (uint64_t)address + size > extended_capacity)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    while (size != 0U)
    {
        uint32_t page = address / extended_page;
        uint32_t column = address % extended_page;
        uint32_t chunk = extended_page - column;
        if (chunk > size)
            chunk = size;
        if (select_nand_target(&page) != 0 ||
            exec(&active.page_read, page, QSPI_MEM_NO_DATA, NULL, 0U, 100U) != 0)
            return NP_FLASH_FAULT_PAGE_READ;
        if (wait_ready(active.page_read_timeout_us, NULL) != 0)
            return NP_FLASH_FAULT_BUSY_WAIT;
        if (exec(&active.read, column, QSPI_MEM_DATA_IN, data, chunk, 5000U) != 0)
            return NP_FLASH_FAULT_DATA;
        address += chunk;
        data += chunk;
        size -= chunk;
    }
    return 0;
}

static int program_chunk(uint32_t address, const uint8_t *data, uint32_t size)
{
    if (write_enable() != 0)
        return NP_FLASH_FAULT_PROGRAM;
    if (active.kind == SPI_FLASH_KIND_NAND)
    {
        uint32_t page = address / active.page_size;
        uint32_t column = address % active.page_size;
        if (select_nand_target(&page) != 0 ||
            exec(&active.program_load, column, QSPI_MEM_DATA_OUT, (void *)data, size, 5000U) != 0 ||
            exec(&active.program_execute, page, QSPI_MEM_NO_DATA, NULL, 0U, 100U) != 0)
            return NP_FLASH_FAULT_PROGRAM;
    }
    else if (exec(&active.program_load, address, QSPI_MEM_DATA_OUT, (void *)data, size, 5000U) != 0)
        return NP_FLASH_FAULT_PROGRAM;
    return wait_ready(active.page_program_timeout_us, NULL) == 0 ? 0
                                                                : NP_FLASH_FAULT_BUSY_WAIT;
}

static bool all_erased(const uint8_t *data, uint32_t size)
{
    while (size-- != 0U)
        if (*data++ != 0xffU)
            return false;
    return true;
}

static int program_raw_chunk(uint32_t address, const uint8_t *data, uint32_t size)
{
    uint32_t extended_page = active.page_size + active.spare_size;
    uint32_t page = address / extended_page;
    uint32_t column = address % extended_page;

    if (size > extended_page - column || select_nand_target(&page) != 0 || write_enable() != 0 ||
        exec(&active.program_load, column, QSPI_MEM_DATA_OUT, (void *)data, size, 5000U) != 0 ||
        exec(&active.program_execute, page, QSPI_MEM_NO_DATA, NULL, 0U, 100U) != 0)
        return NP_FLASH_FAULT_PROGRAM;
    return wait_ready(active.page_program_timeout_us, NULL) == 0 ? 0
                                                                : NP_FLASH_FAULT_BUSY_WAIT;
}

static int program_pages(uint32_t address, const uint8_t *data, uint32_t size, uint32_t unit,
                         bool skip_blank_pages, bool raw)
{
    while (size != 0U)
    {
        uint32_t chunk = unit - (address % unit);
        int result;
        if (chunk > size)
            chunk = size;
        if (skip_blank_pages && all_erased(data, chunk))
            result = 0;
        else if (raw)
            result = program_raw_chunk(address, data, chunk);
        else
            result = program_chunk(address, data, chunk);
        if (result != 0)
            return result > 0 ? result : NP_FLASH_FAULT_PROGRAM;
        address += chunk;
        data += chunk;
        size -= chunk;
    }
    return 0;
}

int flash_engine_program(uint32_t address, const uint8_t *data, uint32_t size)
{
    abort_requested = false;
    if (!configured || !board_target_is_enabled() || data == NULL || size == 0U ||
        (uint64_t)address + size > active.capacity_bytes)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    return program_pages(address, data, size, active.page_size, false, false);
}

int flash_engine_program_raw(uint32_t address, const uint8_t *data, uint32_t size)
{
    uint32_t extended_page = active.page_size + active.spare_size;
    uint64_t extended_capacity =
        (uint64_t)active.block_count * active.pages_per_block * extended_page;

    abort_requested = false;
    if (!configured || !board_target_is_enabled() || data == NULL ||
        active.kind != SPI_FLASH_KIND_NAND || active.spare_size == 0U || size == 0U ||
        (uint64_t)address + size > extended_capacity)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    return program_pages(address, data, size, extended_page, false, true);
}

int flash_engine_program_stream(uint32_t address, const uint8_t *data, uint32_t size, bool raw,
                                bool skip_blank_pages)
{
    uint32_t unit = active.page_size;
    uint64_t capacity = active.capacity_bytes;

    abort_requested = false;
    if (raw)
    {
        if (active.kind != SPI_FLASH_KIND_NAND || active.spare_size == 0U)
            return NP_FLASH_FAULT_NOT_CONFIGURED;
        unit += active.spare_size;
        capacity = (uint64_t)active.block_count * active.pages_per_block * unit;
    }
    if (!configured || !board_target_is_enabled() || data == NULL || unit == 0U || size == 0U ||
        (uint64_t)address + size > capacity)
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    return program_pages(address, data, size, unit, skip_blank_pages, raw);
}

int flash_engine_erase(uint32_t address, uint32_t size)
{
    const uint32_t base_erase_size = active.page_size * active.pages_per_block;

    abort_requested = false;
    if (!configured || !board_target_is_enabled())
        return NP_FLASH_FAULT_NOT_CONFIGURED;
    if (active.flags & SPI_FLASH_PROFILE_F_NO_ERASE)
        return 0;
    if (base_erase_size == 0U || size == 0U || address % base_erase_size ||
        size % base_erase_size || (uint64_t)address + size > active.capacity_bytes)
        return NP_FLASH_FAULT_GENERIC;
    while (size != 0U)
    {
        uint32_t erase_size = base_erase_size;
        uint32_t erase_address;
        const spi_mem_op_profile_v3_t *erase_op = &active.erase;
        if (active.kind == SPI_FLASH_KIND_NAND)
        {
            erase_address = address / active.page_size;
            if (select_nand_target(&erase_address) != 0)
                return NP_FLASH_FAULT_ERASE;
        }
        else
        {
            erase_address = address;
            for (uint32_t i = 0U; i < active.erase_type_count; ++i)
            {
                uint32_t candidate = active.erase_types[i].size;
                if (candidate && candidate <= size && address % candidate == 0U &&
                    candidate > erase_size)
                {
                    erase_size = candidate;
                    erase_op = &active.erase_types[i].operation;
                }
            }
        }
        if (write_enable() != 0 ||
            exec(erase_op, erase_address, QSPI_MEM_NO_DATA, NULL, 0U, 100U) != 0)
            return NP_FLASH_FAULT_ERASE;
        if (wait_ready(active.block_erase_timeout_us, NULL) != 0)
            return NP_FLASH_FAULT_BUSY_WAIT;
        address += erase_size;
        size -= erase_size;
    }
    return 0;
}

void flash_engine_abort(void)
{
    abort_requested = true;
    qspi_mem_abort();
}

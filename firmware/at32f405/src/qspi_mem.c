#include "qspi_mem.h"
#include "at32f402_405_dma.h"
#include "at32f402_405_gpio.h"
#include "at32f402_405_qspi.h"
#include "board.h"
#include <stddef.h>

static bool initialized;
static qspi_clk_div_type selected_div;
static qspi_clk_mode_type selected_mode;
static uint32_t selected_frequency_khz;

static void dma_configure(void)
{
    dma_init_type cfg;

    dma_reset(DMA2_CHANNEL1);
    dma_default_para_init(&cfg);
    cfg.buffer_size = 1U;
    cfg.loop_mode_enable = FALSE;
    cfg.direction = DMA_DIR_PERIPHERAL_TO_MEMORY;
    cfg.memory_base_addr = 0U;
    cfg.memory_data_width = DMA_MEMORY_DATA_WIDTH_WORD;
    cfg.memory_inc_enable = TRUE;
    cfg.peripheral_base_addr = (uint32_t)&QSPI1->dt;
    cfg.peripheral_data_width = DMA_PERIPHERAL_DATA_WIDTH_WORD;
    cfg.peripheral_inc_enable = FALSE;
    cfg.priority = DMA_PRIORITY_VERY_HIGH;
    dma_init(DMA2_CHANNEL1, &cfg);
    dmamux_init(DMA2MUX_CHANNEL1, DMAMUX_DMAREQ_ID_QSPI1);
    dmamux_enable(DMA2, TRUE);
    dma_flag_clear(DMA2_FDT1_FLAG);
}

static bool mode_for(const spi_mem_op_profile_v3_t *f, qspi_operate_mode_type *mode)
{
    uint8_t a = f->address_nbytes ? f->address_width : f->instruction_width;
    uint8_t d = f->data_width ? f->data_width : a;
    if (f->flags & SPI_MEM_OP_F_DTR)
        return false;
    if (f->instruction_width == 1U && a == 1U && d == 1U)
        *mode = QSPI_OPERATE_MODE_111;
    else if (f->instruction_width == 1U && a == 1U && d == 2U)
        *mode = QSPI_OPERATE_MODE_112;
    else if (f->instruction_width == 1U && a == 1U && d == 4U)
        *mode = QSPI_OPERATE_MODE_114;
    else if (f->instruction_width == 1U && a == 2U && d == 2U)
        *mode = QSPI_OPERATE_MODE_122;
    else if (f->instruction_width == 1U && a == 4U && d == 4U)
        *mode = QSPI_OPERATE_MODE_144;
    else if (f->instruction_width == 2U && a == 2U && d == 2U)
        *mode = QSPI_OPERATE_MODE_222;
    else if (f->instruction_width == 4U && a == 4U && d == 4U)
        *mode = QSPI_OPERATE_MODE_444;
    else
        return false;
    return true;
}

static qspi_clk_div_type clock_div(uint32_t khz, uint32_t *divisor)
{
    const uint32_t core_khz = system_core_clock / 1000U;
    if (core_khz / 2U <= khz)
    {
        *divisor = 2U;
        return QSPI_CLK_DIV_2;
    }
    if (core_khz / 3U <= khz)
    {
        *divisor = 3U;
        return QSPI_CLK_DIV_3;
    }
    if (core_khz / 4U <= khz)
    {
        *divisor = 4U;
        return QSPI_CLK_DIV_4;
    }
    if (core_khz / 5U <= khz)
    {
        *divisor = 5U;
        return QSPI_CLK_DIV_5;
    }
    if (core_khz / 6U <= khz)
    {
        *divisor = 6U;
        return QSPI_CLK_DIV_6;
    }
    if (core_khz / 8U <= khz)
    {
        *divisor = 8U;
        return QSPI_CLK_DIV_8;
    }
    if (core_khz / 10U <= khz)
    {
        *divisor = 10U;
        return QSPI_CLK_DIV_10;
    }
    *divisor = 12U;
    return QSPI_CLK_DIV_12;
}

int qspi_mem_init(uint32_t frequency_khz, uint8_t spi_mode)
{
    gpio_init_type gpio;
    uint32_t divisor;
    if (frequency_khz == 0U || frequency_khz > NP_BOARD_MAX_QSPI_KHZ ||
        (spi_mode != 0U && spi_mode != 3U))
        return -1;
    /* Configure QSPI1 and its resident DMA channel once. Individual flash
     * operations only update the direction, address and transfer count. */
    crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_GPIOB_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_DMA2_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_QSPI1_PERIPH_CLOCK, TRUE);
    gpio_default_para_init(&gpio);
    gpio.gpio_mode = GPIO_MODE_MUX;
    gpio.gpio_out_type = GPIO_OUTPUT_PUSH_PULL;
    gpio.gpio_pull = GPIO_PULL_NONE;
    gpio.gpio_drive_strength = GPIO_DRIVE_STRENGTH_STRONGER;
    gpio.gpio_pins = GPIO_PINS_15;
    gpio_init(GPIOA, &gpio);
    gpio_pin_mux_config(GPIOA, GPIO_PINS_SOURCE15, GPIO_MUX_11);
    gpio.gpio_pins = GPIO_PINS_3 | GPIO_PINS_4 | GPIO_PINS_5 | GPIO_PINS_7;
    gpio_init(GPIOB, &gpio);
    gpio_pin_mux_config(GPIOB, GPIO_PINS_SOURCE3, GPIO_MUX_11);
    gpio_pin_mux_config(GPIOB, GPIO_PINS_SOURCE4, GPIO_MUX_11);
    gpio_pin_mux_config(GPIOB, GPIO_PINS_SOURCE5, GPIO_MUX_11);
    gpio_pin_mux_config(GPIOB, GPIO_PINS_SOURCE7, GPIO_MUX_11);
    gpio.gpio_pull = GPIO_PULL_UP;
    gpio.gpio_pins = GPIO_PINS_6;
    gpio_init(GPIOB, &gpio);
    gpio_pin_mux_config(GPIOB, GPIO_PINS_SOURCE6, GPIO_MUX_11);
    qspi_reset(QSPI1);
    qspi_xip_enable(QSPI1, FALSE);
    selected_mode = spi_mode == 3U ? QSPI_SCK_MODE_3 : QSPI_SCK_MODE_0;
    selected_div = clock_div(frequency_khz, &divisor);
    selected_frequency_khz = (system_core_clock / 1000U) / divisor;
    qspi_sck_mode_set(QSPI1, selected_mode);
    qspi_clk_division_set(QSPI1, selected_div);
    qspi_auto_ispc_enable(QSPI1);
    qspi_dma_rx_threshold_set(QSPI1, QSPI_DMA_FIFO_THOD_WORD08);
    qspi_dma_tx_threshold_set(QSPI1, QSPI_DMA_FIFO_THOD_WORD08);
    dma_configure();
    initialized = true;
    return 0;
}

void qspi_mem_deinit(void)
{
    if (!initialized)
        return;
    qspi_dma_enable(QSPI1, FALSE);
    dma_channel_enable(DMA2_CHANNEL1, FALSE);
    qspi_reset(QSPI1);
    initialized = false;
    selected_frequency_khz = 0U;
}

uint32_t qspi_mem_frequency_khz(void)
{
    return initialized ? selected_frequency_khz : 0U;
}

bool qspi_mem_supports(const qspi_mem_op_t *op)
{
    qspi_operate_mode_type mode;
    return op != NULL && op->format.address_nbytes <= 4U && op->format.dummy_cycles <= 32U &&
           mode_for(&op->format, &mode);
}

static bool expired(uint32_t start, uint32_t timeout)
{
    return (uint32_t)(board_millis() - start) > timeout;
}

static int wait_command(uint32_t start, uint32_t timeout)
{
    while (qspi_flag_get(QSPI1, QSPI_CMDSTS_FLAG) == RESET)
        if (expired(start, timeout))
            return -1;
    qspi_flag_clear(QSPI1, QSPI_CMDSTS_FLAG);
    return 0;
}

static void dma_start(enum qspi_mem_direction dir, uint8_t *data, uint32_t size)
{
    dma_channel_enable(DMA2_CHANNEL1, FALSE);
    DMA2_CHANNEL1->ctrl_bit.dtd = dir == QSPI_MEM_DATA_OUT ? 1U : 0U;
    DMA2_CHANNEL1->maddr = (uint32_t)data;
    dma_data_number_set(DMA2_CHANNEL1, (uint16_t)(size / 4U));
    dma_flag_clear(DMA2_FDT1_FLAG);
    dma_channel_enable(DMA2_CHANNEL1, TRUE);
}

int qspi_mem_wait_ready(const spi_mem_op_profile_v3_t *status_op, uint32_t address,
                        uint8_t busy_mask, uint32_t timeout_ms, uint8_t *final_status)
{
    /* The first member is an enum; seed the aggregate with its typed zero
     * value so ARMCC does not diagnose an integer-to-enum initializer. */
    qspi_cmd_type cmd = {FALSE};
    qspi_operate_mode_type mode;
    uint32_t start;
    uint8_t busy_pos = 0U;

    /* Let the QSPI peripheral poll the flash busy bit instead of spending a
     * USB/protocol loop on one-byte status reads. */
    if (!initialized || status_op == NULL || !(status_op->flags & SPI_MEM_OP_F_VALID) ||
        status_op->address_nbytes > 4U || status_op->dummy_cycles > 32U || busy_mask == 0U ||
        (busy_mask & (uint8_t)(busy_mask - 1U)) != 0U)
        return -1;
    while (((busy_mask >> busy_pos) & 1U) == 0U)
        ++busy_pos;
    if (!mode_for(status_op, &mode))
        return -1;
    cmd.instruction_code = status_op->opcode;
    cmd.instruction_length = QSPI_CMD_INSLEN_1_BYTE;
    cmd.address_code = address;
    cmd.address_length = (qspi_cmd_adrlen_type)status_op->address_nbytes;
    cmd.data_counter = 0U;
    cmd.second_dummy_cycle_num = status_op->dummy_cycles;
    cmd.operation_mode = mode;
    cmd.read_status_config = QSPI_RSTSC_HW_AUTO;
    cmd.read_status_enable = TRUE;
    cmd.write_data_enable = FALSE;
    qspi_busy_config(QSPI1, (qspi_busy_pos_type)busy_pos);
    qspi_flag_clear(QSPI1, QSPI_CMDSTS_FLAG);
    start = board_millis();
    qspi_cmd_operation_kick(QSPI1, &cmd);
    if (wait_command(start, timeout_ms) != 0)
    {
        qspi_mem_abort();
        return -1;
    }
    if (final_status != NULL)
        *final_status = (uint8_t)QSPI1->rsts_bit.spists;
    return 0;
}

int qspi_mem_exec(const qspi_mem_op_t *op, uint32_t timeout_ms)
{
    /* The first member is an enum; seed the aggregate with its typed zero
     * value so ARMCC does not diagnose an integer-to-enum initializer. */
    qspi_cmd_type cmd = {FALSE};
    qspi_operate_mode_type mode;
    uint32_t start;
    bool use_dma;
    if (!initialized || !qspi_mem_supports(op) || (op->data_length != 0U && op->data == NULL))
        return -1;
    cmd.instruction_code = op->format.opcode;
    cmd.instruction_length = QSPI_CMD_INSLEN_1_BYTE;
    cmd.address_code = op->address;
    cmd.address_length = (qspi_cmd_adrlen_type)op->format.address_nbytes;
    cmd.data_counter = op->data_length;
    cmd.second_dummy_cycle_num = op->format.dummy_cycles;
    (void)mode_for(&op->format, &mode);
    cmd.operation_mode = mode;
    cmd.read_status_config = QSPI_RSTSC_HW_AUTO;
    cmd.write_data_enable = (confirm_state)(op->direction != QSPI_MEM_DATA_IN);
    qspi_flag_clear(QSPI1, QSPI_CMDSTS_FLAG);
    start = board_millis();
    use_dma = op->data_length >= 32U && (op->data_length & 3U) == 0U &&
              (((uintptr_t)op->data & 3U) == 0U);
    if (use_dma)
    {
        qspi_dma_enable(QSPI1, TRUE);
        dma_start(op->direction, op->data, op->data_length);
    }
    qspi_cmd_operation_kick(QSPI1, &cmd);
    if (use_dma)
    {
        while (dma_flag_get(DMA2_FDT1_FLAG) == RESET)
            if (expired(start, timeout_ms))
                goto fail;
        dma_flag_clear(DMA2_FDT1_FLAG);
        dma_channel_enable(DMA2_CHANNEL1, FALSE);
        qspi_dma_enable(QSPI1, FALSE);
    }
    else if (op->direction == QSPI_MEM_DATA_IN)
    {
        uint32_t offset = 0U;
        while (offset < op->data_length)
        {
            uint32_t n = op->data_length - offset;
            if (n > 32U)
                n = 32U;
            while (qspi_flag_get(QSPI1, QSPI_RXFIFORDY_FLAG) == RESET)
                if (expired(start, timeout_ms))
                    goto fail;
            for (uint32_t i = 0U; i < n; ++i)
                op->data[offset++] = qspi_byte_read(QSPI1);
        }
    }
    else if (op->direction == QSPI_MEM_DATA_OUT)
    {
        for (uint32_t i = 0; i < op->data_length; ++i)
        {
            while (qspi_flag_get(QSPI1, QSPI_TXFIFORDY_FLAG) == RESET)
                if (expired(start, timeout_ms))
                    goto fail;
            qspi_byte_write(QSPI1, op->data[i]);
        }
    }
    return wait_command(start, timeout_ms);
fail:
    qspi_mem_abort();
    return -1;
}

int qspi_mem_abort(void)
{
    qspi_dma_enable(QSPI1, FALSE);
    dma_channel_enable(DMA2_CHANNEL1, FALSE);
    dma_flag_clear(DMA2_FDT1_FLAG);
    qspi_reset(QSPI1);
    qspi_xip_enable(QSPI1, FALSE);
    qspi_sck_mode_set(QSPI1, selected_mode);
    qspi_clk_division_set(QSPI1, selected_div);
    qspi_auto_ispc_enable(QSPI1);
    qspi_dma_rx_threshold_set(QSPI1, QSPI_DMA_FIFO_THOD_WORD08);
    qspi_dma_tx_threshold_set(QSPI1, QSPI_DMA_FIFO_THOD_WORD08);
    dma_configure();
    return 0;
}
void qspi_mem_irq_handler(void) {}
void qspi_mem_dma_irq_handler(void) {}

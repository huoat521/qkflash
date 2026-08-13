#include "board.h"

#define XLAT_OE_PORT GPIOC
#define XLAT_OE_PIN GPIO_PINS_13
#define POWER_PORT GPIOF
#define POWER_PIN GPIO_PINS_7
#define VOLTAGE_SELECT_PORT GPIOA
#define VOLTAGE_SELECT_PIN GPIO_PINS_12
#define LED_PORT GPIOA
#define LED_ERROR GPIO_PINS_1
#define LED_ACTIVITY GPIO_PINS_2

static volatile uint32_t ticks;
static bool target_enabled;
static uint16_t selected_voltage_mv = 1800U;
static volatile bool led_operation_active;
static volatile uint32_t led_toggle_tick;

static void led_activity_write(bool on)
{
    if (on)
        gpio_bits_reset(LED_PORT, LED_ACTIVITY);
    else
        gpio_bits_set(LED_PORT, LED_ACTIVITY);
}

static void led_error_write(bool on)
{
    if (on)
        gpio_bits_reset(LED_PORT, LED_ERROR);
    else
        gpio_bits_set(LED_PORT, LED_ERROR);
}

void SysTick_Handler(void)
{
    ++ticks;
    if (led_operation_active && (uint32_t)(ticks - led_toggle_tick) >= 125U)
    {
        gpio_bits_toggle(LED_PORT, LED_ACTIVITY);
        led_toggle_tick = ticks;
    }
}
uint32_t board_millis(void)
{
    return ticks;
}
void board_delay_ms(uint32_t ms)
{
    uint32_t start = ticks;
    while ((uint32_t)(ticks - start) < ms)
    {
        __WFI();
    }
}

static void adc_init(void)
{
    adc_base_config_type cfg;
    crm_periph_clock_enable(CRM_ADC1_PERIPH_CLOCK, TRUE);
    adc_reset(ADC1);
    adc_clock_div_set(ADC_DIV_16);
    adc_base_default_para_init(&cfg);
    cfg.sequence_mode = FALSE;
    cfg.repeat_mode = FALSE;
    cfg.data_align = ADC_RIGHT_ALIGNMENT;
    cfg.ordinary_channel_length = 1;
    adc_base_config(ADC1, &cfg);
    adc_ordinary_channel_set(ADC1, ADC_CHANNEL_0, 1, ADC_SAMPLETIME_239_5);
    adc_ordinary_conversion_trigger_set(ADC1, ADC12_ORDINARY_TRIG_SOFTWARE, TRUE);
    adc_enable(ADC1, TRUE);
    adc_calibration_init(ADC1);
    while (adc_calibration_init_status_get(ADC1))
    {
    }
    adc_calibration_start(ADC1);
    while (adc_calibration_status_get(ADC1))
    {
    }
}

void board_init(void)
{
    gpio_init_type gpio;
    nvic_priority_group_config(NVIC_PRIORITY_GROUP_4);
    crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_GPIOC_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_GPIOF_PERIPH_CLOCK, TRUE);
    gpio_default_para_init(&gpio);
    gpio.gpio_drive_strength = GPIO_DRIVE_STRENGTH_STRONGER;
    gpio.gpio_out_type = GPIO_OUTPUT_PUSH_PULL;
    gpio.gpio_mode = GPIO_MODE_OUTPUT;
    gpio.gpio_pull = GPIO_PULL_NONE;
    gpio_bits_reset(XLAT_OE_PORT, XLAT_OE_PIN);
    gpio.gpio_pins = XLAT_OE_PIN;
    gpio_init(XLAT_OE_PORT, &gpio);
    gpio_bits_reset(POWER_PORT, POWER_PIN);
    gpio.gpio_pins = POWER_PIN;
    gpio_init(POWER_PORT, &gpio);
    /* PA12 low is the hardware-safe default: TLV758P regulates to 1.8 V. */
    gpio_bits_reset(VOLTAGE_SELECT_PORT, VOLTAGE_SELECT_PIN);
    gpio.gpio_pins = VOLTAGE_SELECT_PIN;
    gpio_init(VOLTAGE_SELECT_PORT, &gpio);
    gpio.gpio_pins = LED_ACTIVITY | LED_ERROR;
    gpio_init(LED_PORT, &gpio);
    led_operation_active = false;
    led_activity_write(false);
    led_error_write(false);
    gpio.gpio_mode = GPIO_MODE_ANALOG;
    gpio.gpio_pins = GPIO_PINS_0;
    gpio_init(GPIOA, &gpio);
    adc_init();
    SysTick_Config(system_core_clock / 1000U);
}
bool board_target_enable(bool enable, uint32_t millivolts)
{
    uint16_t measured;

    /* Never switch the LDO feedback divider while the socket is powered. */
    gpio_bits_reset(XLAT_OE_PORT, XLAT_OE_PIN);
    gpio_bits_reset(POWER_PORT, POWER_PIN);
    target_enabled = false;
    if (!enable)
    {
        gpio_bits_reset(VOLTAGE_SELECT_PORT, VOLTAGE_SELECT_PIN);
        selected_voltage_mv = 1800U;
        return true;
    }

    if (millivolts != 1800U && millivolts != 3300U)
        return false;

    if (millivolts == 3300U)
        gpio_bits_set(VOLTAGE_SELECT_PORT, VOLTAGE_SELECT_PIN);
    else
        gpio_bits_reset(VOLTAGE_SELECT_PORT, VOLTAGE_SELECT_PIN);
    selected_voltage_mv = (uint16_t)millivolts;

    board_delay_ms(2U);
    gpio_bits_set(POWER_PORT, POWER_PIN);
    board_delay_ms(20U);
    measured = board_target_voltage_mv();
    if (measured + 200U < millivolts || measured > millivolts + 200U)
    {
        gpio_bits_reset(POWER_PORT, POWER_PIN);
        return false;
    }

    gpio_bits_set(XLAT_OE_PORT, XLAT_OE_PIN);
    target_enabled = true;
    return true;
}
bool board_target_is_enabled(void)
{
    return target_enabled;
}
void board_target_reset(bool asserted)
{
    (void)asserted;
}
uint16_t board_target_voltage_mv(void)
{
    uint32_t sum = 0U;
    for (uint32_t sample = 0U; sample < 8U; ++sample)
    {
        uint32_t start;
        adc_flag_clear(ADC1, ADC_CCE_FLAG);
        adc_ordinary_software_trigger_enable(ADC1, TRUE);
        start = ticks;
        while (adc_flag_get(ADC1, ADC_CCE_FLAG) == RESET)
            if ((uint32_t)(ticks - start) > 10U)
                return 0U;
        sum += adc_ordinary_conversion_data_get(ADC1);
    }
    return (uint16_t)((sum * 6600U + 16380U) / (4095U * 8U));
}
uint16_t board_target_selected_voltage_mv(void)
{
    return selected_voltage_mv;
}
void board_error(void)
{
    board_led_fatal_error();
    __disable_irq();
    gpio_bits_reset(XLAT_OE_PORT, XLAT_OE_PIN);
    gpio_bits_reset(POWER_PORT, POWER_PIN);
    gpio_bits_reset(VOLTAGE_SELECT_PORT, VOLTAGE_SELECT_PIN);
    for (;;)
        __WFI();
}

void board_led_ready(void)
{
    led_operation_active = false;
    led_activity_write(true);
    led_error_write(false);
}

void board_led_operation_start(void)
{
    led_operation_active = true;
    led_toggle_tick = ticks;
    led_activity_write(true);
    led_error_write(false);
}

void board_led_operation_finish(bool success)
{
    led_operation_active = false;
    led_activity_write(success);
    led_error_write(!success);
}

void board_led_fatal_error(void)
{
    led_operation_active = false;
    led_activity_write(false);
    led_error_write(true);
}

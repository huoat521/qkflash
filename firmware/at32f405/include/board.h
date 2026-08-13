#ifndef QKFLASH_AT32F405_BOARD_H
#define QKFLASH_AT32F405_BOARD_H

#include "at32f402_405.h"
#include <stdbool.h>
#include <stdint.h>

#define NP_BOARD_MAX_QSPI_KHZ 72000U
#define NP_AT32_MAX_PAYLOAD (32U * 1024U)

void system_clock_config(void);
void board_init(void);
bool board_target_enable(bool enable, uint32_t millivolts);
bool board_target_is_enabled(void);
/* Protocol compatibility hook; the current schematic has no MCU target-reset connection. */
void board_target_reset(bool asserted);
uint16_t board_target_voltage_mv(void);
uint16_t board_target_selected_voltage_mv(void);
uint32_t board_millis(void);
void board_delay_ms(uint32_t ms);
void board_error(void) __attribute__((noreturn));
void board_led_ready(void);
void board_led_operation_start(void);
void board_led_operation_finish(bool success);
void board_led_fatal_error(void);
#endif

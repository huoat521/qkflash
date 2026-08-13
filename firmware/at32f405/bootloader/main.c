#include "board.h"
#include "boot_control.h"
#include "debug_uart.h"

#include <stdio.h>

typedef void (*entry_t)(void);
static void jump_app(uint8_t slot, bool trial) __attribute__((noreturn));

static void jump_app(uint8_t slot, bool trial)
{
    uint32_t address = boot_control_slot_address(slot);
    const uint32_t *v = (const uint32_t *)address;
    entry_t entry = (entry_t)v[1];
    uint32_t bank;
    /* A pending image gets one watchdog-supervised boot attempt. */
    if (trial)
        boot_control_start_trial_watchdog();
    __disable_irq();
    SysTick->CTRL = 0U;
    SysTick->LOAD = 0U;
    SysTick->VAL = 0U;
    SCB->ICSR = SCB_ICSR_PENDSTCLR_Msk | SCB_ICSR_PENDSVCLR_Msk;
    for (bank = 0U; bank < (sizeof(NVIC->ICER) / sizeof(NVIC->ICER[0])); ++bank)
    {
        NVIC->ICER[bank] = 0xFFFFFFFFU;
        NVIC->ICPR[bank] = 0xFFFFFFFFU;
    }
    /* Reset the interrupt/vector state before entering the slot image. */
    SCB->VTOR = address;
    __DSB();
    __ISB();
    __set_MSP(v[0]);
    /* Enter the application with the reset-default interrupt state. */
    __enable_irq();
    entry();
    for (;;)
    {
    }
}

int main(void)
{
    char buf[256];
    uint8_t slot;
    SCB->VTOR = NP_AT32_BOOT_ADDRESS;
    system_clock_config();
    board_init();
    board_target_enable(false, 0U);
    debug_uart_init();
    debug_uart_write("\r\nQKFlash AT32 A/B bootloader\r\n");
    /* Metadata selects a pending trial image first, then the confirmed image
     * and finally the other valid slot as a recovery fallback. */
    slot = boot_control_select_app();
    if (slot < 2U)
    {
        sprintf((char *)buf, "jump to %d", slot);
        debug_uart_write(buf);
        jump_app(slot, true);
    }

    debug_uart_write("No valid application; use BOOT0 ROM ISP for recovery\r\n");
    for (;;)
    {
    }
}

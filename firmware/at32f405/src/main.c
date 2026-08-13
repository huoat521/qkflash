#include "board.h"
#include "boot_control.h"
#include "debug_uart.h"
#include "protocol_engine.h"
#include "qspi_mem.h"
#include "usb_device.h"

int main(void)
{
    /* The linker places this application at its selected A/B slot address. */
    SCB->VTOR = NP_FIRMWARE_ADDRESS;
    __DSB();
    __ISB();
    /* Also recover when started by a debugger or an older bootloader. */
    __enable_irq();
    system_clock_config();
    board_init();
    debug_uart_init();
    debug_uart_write("\r\nQKFlash AT32 application start\r\n");
    /* Keep the target socket powered off until a host operation enables it. */
    board_target_enable(false, 0U);
    if (qspi_mem_init(1000U, 0U) != 0)
        board_error();
    protocol_engine_init();
    usb_device_init();
    board_led_ready();
    if (!boot_control_confirm_running(NP_FIRMWARE_SLOT))
        debug_uart_write("Boot metadata confirmation failed\r\n");
    else
        debug_uart_write("Application slot confirmed\r\n");
    /* USB and protocol work are intentionally kept in the foreground loop;
     * the USB ISR only moves completed DMA buffers into the queues. */
    for (;;)
    {
        usb_device_poll();
        protocol_engine_poll();
        boot_control_watchdog_reload();
    }
}

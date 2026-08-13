#ifndef QKFLASH_AT32_BOOT_CONTROL_H
#define QKFLASH_AT32_BOOT_CONTROL_H

#include <stdbool.h>
#include <stdint.h>

#define NP_AT32_BOOT_ADDRESS 0x08000000U
#define NP_AT32_BOOT_SIZE 0x00005000U
#define NP_AT32_APP_A_ADDRESS 0x08005000U
#define NP_AT32_APP_B_ADDRESS 0x08022000U
#define NP_AT32_APP_SLOT_SIZE 0x0001D000U
#define NP_AT32_APP_MAX_SIZE NP_AT32_APP_SLOT_SIZE
#define NP_AT32_METADATA0_ADDRESS 0x0803F000U
#define NP_AT32_METADATA1_ADDRESS 0x0803F800U
#define NP_AT32_FLASH_END 0x08040000U
#define NP_AT32_SRAM_BASE 0x20000000U
/* One past the last SRAM byte (102 KiB). Cortex-M reset SP may equal this. */
#define NP_AT32_SRAM_END 0x20019800U
#define NP_AT32_SLOT_NONE 0xffU

#if defined(NP_AT32_APP_A)
#define NP_FIRMWARE_VERSION "6.4.3-at32-a"
#define NP_FIRMWARE_SLOT 0U
#define NP_FIRMWARE_ADDRESS NP_AT32_APP_A_ADDRESS
#elif defined(NP_AT32_APP_B)
#define NP_FIRMWARE_VERSION "6.4.3-at32-b"
#define NP_FIRMWARE_SLOT 1U
#define NP_FIRMWARE_ADDRESS NP_AT32_APP_B_ADDRESS
#elif defined(NP_AT32_BOOTLOADER)
#define NP_FIRMWARE_VERSION "6.4.3-at32-boot"
#define NP_FIRMWARE_SLOT NP_AT32_SLOT_NONE
#endif

#ifndef NP_FIRMWARE_ADDRESS
#define NP_FIRMWARE_ADDRESS NP_AT32_APP_A_ADDRESS
#endif

uint32_t boot_control_slot_address(uint8_t slot);
uint8_t boot_control_inactive_slot(void);
uint8_t boot_control_select_app(void);
bool boot_control_vector_valid(uint8_t slot);
bool boot_control_mark_pending(uint8_t slot, uint32_t image_size, uint32_t image_crc32,
                               uint32_t version);
bool boot_control_confirm_running(uint8_t slot);
void boot_control_start_trial_watchdog(void);
void boot_control_watchdog_reload(void);

#endif

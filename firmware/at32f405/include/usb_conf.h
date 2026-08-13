#ifndef QKFLASH_AT32_USB_CONF_H
#define QKFLASH_AT32_USB_CONF_H

#include "at32f402_405.h"

#define USE_OTG_DEVICE_MODE
#define USB_OTG_HS
#define USB_ID USB_OTG2_ID
#define OTG_CLOCK CRM_OTGHS_PERIPH_CLOCK
#define OTG_IRQ OTGHS_IRQn
#define OTG_IRQ_HANDLER OTGHS_IRQHandler
#define OTG_PIN_GPIO GPIOB
#define OTG_PIN_GPIO_CLOCK CRM_GPIOB_PERIPH_CLOCK
#define OTG_PIN_VBUS GPIO_PINS_13
#define OTG_PIN_VBUS_SOURCE GPIO_PINS_SOURCE13
#define OTG_PIN_MUX GPIO_MUX_10
#define USB_SPEED_CORE_ID USB_HIGH_SPEED_CORE_ID
#define USB_VBUS_IGNORE

#define USBD_RX_SIZE 128
#define USBD_EP0_TX_SIZE 24
#define USBD_EP1_TX_SIZE 20
#define USBD_EP2_TX_SIZE 20
#define USBD_EP3_TX_SIZE 20
#define USBD_EP4_TX_SIZE 20
#define USBD_EP5_TX_SIZE 20
#define USBD_EP6_TX_SIZE 20
#define USBD_EP7_TX_SIZE 20
#define USBD2_RX_SIZE 512
#define USBD2_EP0_TX_SIZE 64
/*
 * OTG HS has 4 KiB (1024 words) of dedicated FIFO RAM; the AT32 BSP expresses
 * these sizes in 32-bit words.  Both figures below were swept against the USB
 * benchmark: RX peaks at 512 words and loses ~1 MiB/s at 728 because a deeper
 * FIFO delays the transfer-complete interrupt, and the bulk IN endpoint holds
 * its full rate all the way down to 128 words.  The values kept here are the
 * measured optimum plus margin, not a tuning knob worth revisiting.
 */
#define USBD2_EP1_TX_SIZE 320
#define USBD2_EP2_TX_SIZE 20
#define USBD2_EP3_TX_SIZE 20
#define USBD2_EP4_TX_SIZE 20
#define USBD2_EP5_TX_SIZE 20
#define USBD2_EP6_TX_SIZE 20
#define USBD2_EP7_TX_SIZE 20
#define USB_EPT_MAX_NUM 8
#define USBD_SUPPORT_WINUSB 1
/* HS enumeration is verified; use the integrated OTG DMA engine. */
#define OTG_USE_DMA

void usb_delay_ms(uint32_t ms);
void usb_delay_us(uint32_t us);

#endif

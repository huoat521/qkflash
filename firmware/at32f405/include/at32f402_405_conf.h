#ifndef QKFLASH_AT32F402_405_CONF_H
#define QKFLASH_AT32F402_405_CONF_H

#define HEXT_VALUE ((uint32_t)12000000)
#define HEXT_STARTUP_TIMEOUT ((uint16_t)0x3000)
#define HICK_VALUE ((uint32_t)8000000)
#define LEXT_VALUE ((uint32_t)32768)

#define ADC_MODULE_ENABLED
#define CRC_MODULE_ENABLED
#define CRM_MODULE_ENABLED
#define DMA_MODULE_ENABLED
#define FLASH_MODULE_ENABLED
#define GPIO_MODULE_ENABLED
#define MISC_MODULE_ENABLED
#define PWC_MODULE_ENABLED
#define QSPI_MODULE_ENABLED
#define SCFG_MODULE_ENABLED
#define USB_MODULE_ENABLED
#define USART_MODULE_ENABLED
#define WDT_MODULE_ENABLED

#include "at32f402_405_adc.h"
#include "at32f402_405_crc.h"
#include "at32f402_405_crm.h"
#include "at32f402_405_dma.h"
#include "at32f402_405_flash.h"
#include "at32f402_405_gpio.h"
#include "at32f402_405_misc.h"
#include "at32f402_405_pwc.h"
#include "at32f402_405_qspi.h"
#include "at32f402_405_scfg.h"
#include "at32f402_405_usart.h"
#include "at32f402_405_usb.h"
#include "at32f402_405_wdt.h"

#endif

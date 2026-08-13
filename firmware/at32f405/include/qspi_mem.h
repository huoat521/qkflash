#ifndef QKFLASH_AT32F405_QSPI_MEM_H
#define QKFLASH_AT32F405_QSPI_MEM_H

#include "spi_flash_profile_v3.h"
#include <stdbool.h>
#include <stdint.h>

enum qspi_mem_direction
{
    QSPI_MEM_NO_DATA = 0,
    QSPI_MEM_DATA_IN,
    QSPI_MEM_DATA_OUT,
};

typedef struct
{
    spi_mem_op_profile_v3_t format;
    uint32_t address;
    enum qspi_mem_direction direction;
    uint8_t *data;
    uint32_t data_length;
} qspi_mem_op_t;

int qspi_mem_init(uint32_t frequency_khz, uint8_t spi_mode);
void qspi_mem_deinit(void);
uint32_t qspi_mem_frequency_khz(void);
bool qspi_mem_supports(const qspi_mem_op_t *op);
int qspi_mem_exec(const qspi_mem_op_t *op, uint32_t timeout_ms);
int qspi_mem_wait_ready(const spi_mem_op_profile_v3_t *status_op, uint32_t address,
                        uint8_t busy_mask, uint32_t timeout_ms, uint8_t *final_status);
int qspi_mem_abort(void);
void qspi_mem_irq_handler(void);
void qspi_mem_dma_irq_handler(void);

#endif /* QKFLASH_AT32F405_QSPI_MEM_H */

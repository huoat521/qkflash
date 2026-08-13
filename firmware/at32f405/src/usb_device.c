#include "usb_device.h"
#include "board.h"
#include "usb_conf.h"
#include "usb_core.h"
#include "usbd_int.h"
#include "winusb_class.h"
#include "winusb_desc.h"
#include <stddef.h>
#include <string.h>

static otg_core_type otg;

typedef struct
{
    uint8_t *data;
    uint16_t size;
    uint8_t index;
} stream_completion_t;

typedef struct
{
    volatile bool active;
    /* Bit i is set while OUT endpoint i is armed. Buffer i is permanently
     * paired with that endpoint so the host can ping-pong without waiting for
     * a single endpoint to re-arm. */
    volatile uint8_t armed_mask;
    /* Bit i is set when endpoint i has completed and is waiting to be handed
     * to the protocol engine in schedule order. */
    volatile uint8_t ready_mask;
    uint8_t *buffers[2];
    uint32_t total_size;
    uint32_t chunk_size;
    uint32_t scheduled_size;
    uint8_t next_deliver;
    /* 2 = both OUT endpoints may be armed (peak throughput). 1 = ping-pong a
     * single armed endpoint so verify can overlap the next receive. */
    uint8_t max_armed;
    stream_completion_t slots[2];
} stream_receive_context_t;

static stream_receive_context_t stream_rx;

static const uint8_t stream_out_epts[2] = {USBD_WINUSB_BULK_OUT_EPT, USBD_WINUSB_BULK_OUT2_EPT};

static winusb_struct_type *winusb_state(void)
{
    return (winusb_struct_type *)otg.dev.class_handler->pdata;
}

static uint32_t packet_round(uint32_t size)
{
    return (size + 511U) & ~511U;
}

static void stream_receive_try_arm_index(uint8_t index)
{
    winusb_struct_type *state;
    uint32_t remaining;
    uint32_t receive_size;
    uint8_t bit = (uint8_t)(1U << index);

    if (!stream_rx.active || (stream_rx.armed_mask & bit) != 0U ||
        (stream_rx.ready_mask & bit) != 0U || stream_rx.scheduled_size >= stream_rx.total_size)
        return;
    remaining = stream_rx.total_size - stream_rx.scheduled_size;
    receive_size = remaining < stream_rx.chunk_size ? remaining : stream_rx.chunk_size;
    state = winusb_state();
    if (state == NULL)
        return;
    if (index == 0U)
    {
        state->g_rx_completed = 0U;
        state->g_rxlen = 0U;
        state->g_rx_buff = stream_rx.buffers[0];
    }
    else
    {
        state->g_rx2_completed = 0U;
        state->g_rxlen2 = 0U;
        state->g_rx_buff2 = stream_rx.buffers[1];
    }
    stream_rx.scheduled_size += receive_size;
    stream_rx.armed_mask |= bit;
    usbd_ept_recv(&otg.dev, stream_out_epts[index], stream_rx.buffers[index],
                  (uint16_t)packet_round(receive_size));
}

static void stream_receive_try_arm(void)
{
    uint8_t armed_count =
        (uint8_t)((stream_rx.armed_mask & 1U) + ((stream_rx.armed_mask >> 1) & 1U));
    if (armed_count >= stream_rx.max_armed)
        return;
    stream_receive_try_arm_index(stream_rx.next_deliver);
    armed_count = (uint8_t)((stream_rx.armed_mask & 1U) + ((stream_rx.armed_mask >> 1) & 1U));
    if (armed_count < stream_rx.max_armed)
        stream_receive_try_arm_index(stream_rx.next_deliver ^ 1U);
}

static void stream_receive_complete_index(uint8_t index, uint16_t length)
{
    uint8_t bit = (uint8_t)(1U << index);

    if ((stream_rx.armed_mask & bit) == 0U)
        return;
    stream_rx.armed_mask &= (uint8_t)~bit;
    stream_rx.slots[index].data = stream_rx.buffers[index];
    stream_rx.slots[index].size = length;
    stream_rx.slots[index].index = index;
    stream_rx.ready_mask |= bit;
}

static void stream_receive_irq_tail(void)
{
    winusb_struct_type *state = winusb_state();

    if (!stream_rx.active || state == NULL)
        return;
    if (state->g_rx_completed != 0U)
    {
        state->g_rx_completed = 0U;
        stream_receive_complete_index(0U, state->g_rxlen);
    }
    if (state->g_rx2_completed != 0U)
    {
        state->g_rx2_completed = 0U;
        stream_receive_complete_index(1U, state->g_rxlen2);
    }
    /* Re-arm any free endpoint before leaving the ISR so the sibling pipe's
     * outstanding host URB does not sit behind a NAK. Ready buffers stay
     * locked until the foreground has consumed them in schedule order. */
    stream_receive_try_arm();
}

void usb_delay_ms(uint32_t ms)
{
    board_delay_ms(ms);
}
void usb_delay_us(uint32_t us)
{
    volatile uint32_t n = (system_core_clock / 3000000U) * us;
    while (n--)
        __NOP();
}
void OTGHS_IRQHandler(void)
{
    usbd_irq_handler(&otg);
    stream_receive_irq_tail();
}

void usb_device_init(void)
{
#ifndef USB_VBUS_IGNORE
    gpio_init_type gpio;
    gpio_default_para_init(&gpio);
    crm_periph_clock_enable(OTG_PIN_GPIO_CLOCK, TRUE);
    gpio.gpio_drive_strength = GPIO_DRIVE_STRENGTH_STRONGER;
    gpio.gpio_out_type = GPIO_OUTPUT_PUSH_PULL;
    gpio.gpio_mode = GPIO_MODE_MUX;
    gpio.gpio_pull = GPIO_PULL_DOWN;
    gpio.gpio_pins = OTG_PIN_VBUS;
    gpio_pin_mux_config(OTG_PIN_GPIO, OTG_PIN_VBUS_SOURCE, OTG_PIN_MUX);
    gpio_init(OTG_PIN_GPIO, &gpio);
#endif
    crm_periph_clock_enable(OTG_CLOCK, TRUE);
    crm_pllu_output_set(TRUE);
    while (crm_flag_get(CRM_PLLU_STABLE_FLAG) != SET)
    {
    }
    crm_usb_clock_source_select(CRM_USB_CLOCK_SOURCE_PLLU);
    nvic_irq_enable(OTG_IRQ, 0, 0);
    usbd_init(&otg, USB_SPEED_CORE_ID, USB_ID, &winusb_class_handler, &winusb_desc_handler);
    /* Synopsys DWC2 encoding 7 selects INCR16 AHB bursts. */
    otg.dev.usb_reg->gahbcfg_bit.hbstlen = 7U;
}
void usb_device_poll(void)
{
    winusb_struct_type *state = winusb_state();
    uint8_t *completed_buffer;
    uint16_t completed_length;

    if (stream_rx.active && stream_rx.ready_mask != 0U)
    {
        /* Deliver completions in schedule order even if endpoint 2 finished
         * before endpoint 1. The protocol stream is a single byte sequence. */
        while (stream_rx.active &&
               (stream_rx.ready_mask & (uint8_t)(1U << stream_rx.next_deliver)) != 0U)
        {
            const uint8_t index = stream_rx.next_deliver;
            stream_completion_t completion = stream_rx.slots[index];

            /* Keep ready_mask set across the callback so an ISR cannot re-arm
             * this buffer and overwrite it while verify still reads it. */
            usb_device_receive_callback(completion.data, completion.size);

            {
                uint32_t primask = __get_PRIMASK();
                __disable_irq();
                stream_rx.ready_mask &= (uint8_t)~(1U << index);
                stream_rx.next_deliver ^= 1U;
                if (stream_rx.active)
                    stream_receive_try_arm();
                if (primask == 0U)
                    __enable_irq();
            }
        }
        return;
    }

    if (state == NULL || state->g_rx_completed == 0U)
        return;
    /* Do not call usb_winusb_get_rxdata(): the vendor helper copies every
     * byte to a second 512-byte buffer and only then rearms the endpoint.
     * The protocol engine owns DMA-safe buffers and rearms the next buffer
     * before it validates the completed one. */
    completed_buffer = state->g_rx_buff;
    completed_length = state->g_rxlen;
    state->g_rx_completed = 0U;
    usb_device_receive_callback(completed_buffer, completed_length);
}
int usb_device_transmit(const uint8_t *data, uint32_t size)
{
    if (size > 65535U)
        return -1;
    return usb_winusb_send_data(&otg.dev, (uint8_t *)data, (uint16_t)size) == SUCCESS ? 0 : -1;
}
uint32_t usb_device_transmitted_bytes(void)
{
    return winusb_state() == NULL ? 0U : usb_winusb_tx_done_bytes(&otg.dev);
}
int usb_device_prepare_receive(uint8_t *data, uint32_t size)
{
    winusb_struct_type *state = winusb_state();
    if (state == NULL || data == NULL || size == 0U || size > 65535U || stream_rx.active)
        return -1;
    state->g_rx_completed = 0U;
    state->g_rxlen = 0U;
    state->g_rx_buff = data;
    usbd_ept_recv(&otg.dev, USBD_WINUSB_BULK_OUT_EPT, data, (uint16_t)size);
    return 0;
}
int usb_device_prepare_stream_receive(uint8_t *buffer0, uint8_t *buffer1, uint32_t total_size,
                                      uint32_t chunk_size, bool pipeline)
{
    if (buffer0 == NULL || buffer1 == NULL || total_size == 0U || chunk_size == 0U ||
        packet_round(chunk_size) > 65535U)
        return -1;
    memset(&stream_rx, 0, sizeof(stream_rx));
    stream_rx.buffers[0] = buffer0;
    stream_rx.buffers[1] = buffer1;
    stream_rx.total_size = total_size;
    stream_rx.chunk_size = chunk_size;
    stream_rx.max_armed = pipeline ? 2U : 1U;
    stream_rx.active = true;
    stream_receive_try_arm();
    return stream_rx.armed_mask != 0U ? 0 : -1;
}
void usb_device_cancel_stream_receive(void)
{
    uint32_t primask = __get_PRIMASK();
    __disable_irq();
    memset(&stream_rx, 0, sizeof(stream_rx));
    if (primask == 0U)
        __enable_irq();
}
bool usb_device_tx_idle(void)
{
    winusb_struct_type *state = winusb_state();
    return state == NULL || state->g_tx_completed != 0U;
}

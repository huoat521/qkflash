#ifndef QKFLASH_AT32_USB_DEVICE_H
#define QKFLASH_AT32_USB_DEVICE_H

#include <stdbool.h>
#include <stdint.h>

#define USB_DEVICE_TX_QUEUE_DEPTH 2U

void usb_device_init(void);
void usb_device_poll(void);
int usb_device_transmit(const uint8_t *data, uint32_t size);
/** Bytes retired by the IN-complete interrupt since power-up. */
uint32_t usb_device_transmitted_bytes(void);
int usb_device_prepare_receive(uint8_t *data, uint32_t size);
int usb_device_prepare_stream_receive(uint8_t *buffer0, uint8_t *buffer1, uint32_t total_size,
                                      uint32_t chunk_size, bool pipeline);
void usb_device_cancel_stream_receive(void);
bool usb_device_tx_idle(void);
void usb_device_receive_callback(const uint8_t *data, uint32_t size);

#endif

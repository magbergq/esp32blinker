#ifndef BLINKER_FFI_H
#define BLINKER_FFI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Architectural Note:
 * On ESP32 (`crates/bsp-esp32`), the Wi-Fi SoftAP and TCP stack run in 100% pure `#![no_std]`
 * Rust via `esp-wifi` and `embassy-net`.
 *
 * On legacy ESP8266 (`WeMos / NodeMCU`), Espressif never released open-source register specs
 * or Rust drivers for the 802.11 radio; Wi-Fi requires linking against Espressif's C SDK blobs.
 * This header defines the C-FFI boundary so the C SoftAP socket acceptor can either link against
 * a staticlib build of `blinker-domain` (`BLINKER_USE_RUST_STATICLIB`) or use the matching header-only
 * state machine implementation.
 */

typedef enum {
    BLINK_MODE_SLOW = 0,
    BLINK_MODE_FAST = 1,
    BLINK_MODE_SOS = 2,
    BLINK_MODE_ADJUSTABLE = 3,
    BLINK_MODE_SLOWDOWN = 4,
    BLINK_MODE_SPEEDUP = 5,
    BLINK_MODE_OFF = 6
} BlinkModeTag;

typedef enum {
    LED_STATE_OFF = 0,
    LED_STATE_ON = 1
} LedLogicalState;

#ifdef BLINKER_USE_RUST_STATICLIB
void rust_blinker_init(void);
LedLogicalState rust_blinker_tick(uint32_t delta_ms);
void rust_blinker_cycle_mode(void);
size_t rust_blinker_handle_http(const uint8_t* req_ptr, size_t req_len, uint8_t* resp_ptr, size_t resp_cap);
#endif

#ifdef __cplusplus
}
#endif

#endif /* BLINKER_FFI_H */

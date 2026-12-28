//! Bare-metal ESP8266 firmware entry point for the WeMos D1 / LoLin NodeMCU (`WiFi-ESP8266`).
//!
//! Drives the active-low onboard blue LED on `GPIO2` (`D4`) using [`BlinkScheduler`],
//! cycles all 7 blink modes via the active-low `FLASH` button on `GPIO0` (`D3`), and
//! accepts HTTP control paths (`GET /set?mode=sos HTTP/1.1`) over `UART0` (`115200` baud).

#![no_std]
#![no_main]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod board;

use blinker_domain::{
    handle_http_request, BlinkMode, BlinkScheduler, ButtonEvent, Debouncer, LedState, Milliseconds,
    Polarity, StatusLed,
};
use board::{write_serial_bytes, FlashButton, SerialCommandBuffer, WemosLedPin};
use esp8266_hal::prelude::*;
use esp8266_hal::target::Peripherals;
use panic_halt as _;

/// Fixed control-loop time slice in milliseconds.
const TICK_SLICE_MS: u32 = 10;

/// Debounce window for the mechanical `FLASH` switch on `GPIO0` (`D3`).
const BUTTON_DEBOUNCE_MS: u32 = 30;

#[entry]
fn main() -> ! {
    // INVARIANT: `Peripherals::take()` is called once at the start of `main` before
    // entering the firmware control loop. If the hardware singleton were already taken, spinning
    // safely halts boot without invoking `.unwrap()` in runtime paths.
    let Some(dp) = Peripherals::take() else {
        loop {
            core::hint::spin_loop();
        }
    };

    let pins = dp.GPIO.split();

    // WeMos / NodeMCU ESP-12E ties the onboard blue LED to GPIO2 (D4) with an external pull-up
    // to 3.3V, making it active-low. `StatusLed` encapsulates the polarity inversion.
    let led_pin = WemosLedPin::new(pins.gpio2.into_push_pull_output());
    let Ok(mut status_led) = StatusLed::new(led_pin, Polarity::ActiveLow, LedState::Off) else {
        loop {
            core::hint::spin_loop();
        }
    };

    // The onboard `FLASH` button is wired to GPIO0 (D3) with an external pull-up resistor.
    let flash_button = FlashButton::new(pins.gpio0.into_floating_input());

    let mut serial = dp
        .UART0
        .serial(pins.gpio1.into_uart(), pins.gpio3.into_uart());
    let (mut timer1, _) = dp.TIMER.timers();

    let mut scheduler = BlinkScheduler::new(BlinkMode::Slow);
    let mut debouncer = Debouncer::new(Milliseconds::from_ms(BUTTON_DEBOUNCE_MS));
    let mut cmd_buffer: SerialCommandBuffer<128> = SerialCommandBuffer::new();
    let mut http_response_buf = [0u8; 2048];

    write_serial_bytes(
        &mut serial,
        b"ESP8266 Blinker ready. Press FLASH (D3/GPIO0) or send 'GET /set?mode=sos HTTP/1.1'\r\n",
    );

    let tick_delta = Milliseconds::from_ms(TICK_SLICE_MS);

    loop {
        // 1. Poll non-blocking UART0 for HTTP-formatted commands (e.g. `GET /set?mode=fast HTTP/1.1`)
        poll_serial_http(
            &mut serial,
            &mut cmd_buffer,
            &mut scheduler,
            &mut http_response_buf,
        );

        // 2. Sample and debounce the active-low `FLASH` button on GPIO0 (D3)
        if let Ok(sample) = flash_button.sample() {
            if debouncer.update(sample, tick_delta) == Some(ButtonEvent::Pressed) {
                scheduler.set_mode(scheduler.mode().next_preset());
            }
        }

        // 3. Advance the deterministic blink scheduler by one 10 ms time slice
        let desired_led_state = scheduler.tick(tick_delta);
        let _ = status_led.set(desired_led_state);

        // 4. Wait one hardware timer slice (10 ms)
        timer1.delay_ms(TICK_SLICE_MS);
    }
}

/// Polls one byte from `UART0` and dispatches complete HTTP request lines into [`handle_http_request`].
fn poll_serial_http<S>(
    serial: &mut S,
    cmd_buffer: &mut SerialCommandBuffer<128>,
    scheduler: &mut BlinkScheduler,
    response_buf: &mut [u8],
) where
    S: embedded_hal::serial::Read<u8> + embedded_hal::serial::Write<u8>,
{
    let Some(request_frame) = cmd_buffer.poll_byte(serial) else {
        return;
    };
    let Ok(written) = handle_http_request(request_frame, scheduler, response_buf) else {
        return;
    };
    let Some(resp_slice) = response_buf.get(..written) else {
        return;
    };
    write_serial_bytes(serial, resp_slice);
}

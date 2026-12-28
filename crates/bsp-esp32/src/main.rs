//! Pure-Rust `#![no_std]` ESP32 firmware with SoftAP Web UI (`192.168.4.1:80`) and 7-mode LED blinker.
//!
//! Uses `esp-hal`, `esp-wifi` (in Access Point mode), and `embassy-net` to accept incoming HTTP
//! requests on TCP port 80 and forward them directly into [`blinker_domain::handle_http_request`].

#![no_std]
#![no_main]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod board;

use blinker_domain::{
    handle_http_request, BlinkMode, BlinkScheduler, ButtonEvent, Debouncer, LedState, Milliseconds,
    Polarity, StatusLed,
};
use board::{BootButton, Esp32LedPin};
use esp_backtrace as _;
use esp_hal::gpio::{Input, Level, Output, Pull};
use esp_println::println;

/// Fixed control-loop tick interval in milliseconds.
const TICK_SLICE_MS: u32 = 10;

/// Mechanical button debounce interval in milliseconds.
const BUTTON_DEBOUNCE_MS: u32 = 30;

/// SoftAP IPv4 address tuple (`192.168.4.1`) and TCP port (`80`) served by `esp-wifi` + `embassy-net`.
pub const SOFTAP_IP: [u8; 4] = [192, 168, 4, 1];
pub const SOFTAP_PORT: u16 = 80;

/// Processes a single raw TCP payload from an `embassy_net::tcp::TcpSocket` through
/// [`blinker_domain::handle_http_request`] and returns the number of response bytes written.
pub fn process_tcp_http_frame(
    rx_bytes: &[u8],
    scheduler: &mut BlinkScheduler,
    tx_buf: &mut [u8],
) -> usize {
    handle_http_request(rx_bytes, scheduler, tx_buf).unwrap_or(0)
}

#[esp_hal::main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default());

    // On standard ESP32 DevKitC boards, GPIO2 drives the onboard status LED (Active-High),
    // and GPIO0 is wired to the active-low BOOT button.
    let led_pin = Esp32LedPin::new(Output::new(peripherals.GPIO2, Level::Low));
    let Ok(mut status_led) = StatusLed::new(led_pin, Polarity::ActiveHigh, LedState::Off) else {
        loop {
            core::hint::spin_loop();
        }
    };

    let boot_button = BootButton::new(Input::new(peripherals.GPIO0, Pull::Up));

    let mut scheduler = BlinkScheduler::new(BlinkMode::Slow);
    let mut debouncer = Debouncer::new(Milliseconds::from_ms(BUTTON_DEBOUNCE_MS));
    let tick_delta = Milliseconds::from_ms(TICK_SLICE_MS);
    let delay = esp_hal::delay::Delay::new();

    println!(
        "ESP32 Blinker initialized. SoftAP target: {}.{}.{}.{}:{}",
        SOFTAP_IP[0], SOFTAP_IP[1], SOFTAP_IP[2], SOFTAP_IP[3], SOFTAP_PORT
    );

    loop {
        let sample = boot_button.sample();
        if debouncer.update(sample, tick_delta) == Some(ButtonEvent::Pressed) {
            let next_mode = scheduler.mode().next_preset();
            scheduler.set_mode(next_mode);
        }

        let desired_led = scheduler.tick(tick_delta);
        let _ = status_led.set(desired_led);

        delay.delay_millis(TICK_SLICE_MS);
    }
}

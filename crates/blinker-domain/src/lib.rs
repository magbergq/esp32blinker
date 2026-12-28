//! Portable `#![no_std]` domain core for the NodeMCU ESP8266 and ESP32 Wi-Fi LED Blinker.
//!
//! This crate isolates all hardware-independent application logic from silicon HAL registers:
//! - [`mode`]: Strongly typed [`Milliseconds`], [`PulseDuration`], and [`BlinkMode`] (Slow, Fast,
//!   SOS Morse code, Adjustable ON/OFF, Slowdown ramp, Speedup ramp, and Shut Off).
//! - [`led`]: Polarity-aware [`StatusLed`] and [`DigitalOutput`] abstraction encapsulating the
//!   WeMos/NodeMCU ESP8266 `GPIO2` (`D4`) active-low onboard blue LED.
//! - [`debounce`]: Deterministic [`Debouncer`] filtering mechanical contact bounce on the
//!   `FLASH` (`GPIO0`) button.
//! - [`scheduler`]: Non-blocking [`BlinkScheduler`] state machine using checked/saturating
//!   millisecond arithmetic.
//! - [`http`] & [`web_ui`]: Zero-allocation HTTP/1.1 request parser and responsive HTML/CSS/JS
//!   control panel for the Wi-Fi SoftAP hotspot.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod debounce;
pub mod http;
pub mod led;
pub mod mode;
pub mod scheduler;
pub mod web_ui;

pub use debounce::{ButtonEvent, ButtonState, Debouncer};
pub use http::{handle_http_request, HttpError, SliceWriter};
pub use led::{DigitalOutput, LedError, LedState, OutputPinAdapter, Polarity, StatusLed};
pub use mode::{BlinkMode, Milliseconds, PulseDuration};
pub use scheduler::BlinkScheduler;

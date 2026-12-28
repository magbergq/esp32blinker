//! Board Support Package (BSP) abstractions for modern ESP32 (`esp-hal`).
//!
//! Erases concrete GPIO pin generics at the driver boundary using `Output<'static>` and
//! `Input<'static>`, and implements [`blinker_domain::DigitalOutput`] for `Esp32LedPin`.

use blinker_domain::{ButtonState, DigitalOutput};
use core::convert::Infallible;
use esp_hal::gpio::{Input, Output};

/// Type-erased GPIO output wrapper for the ESP32 onboard LED (`GPIO2`).
///
/// Erasing the pin type into `Output<'static>` avoids propagating complex pin generics
/// into the application state machine (`AGENTS.md` §2.1).
pub struct Esp32LedPin {
    pin: Output<'static>,
}

impl Esp32LedPin {
    /// Wraps a type-erased `esp_hal::gpio::Output<'static>` driver.
    #[must_use]
    pub const fn new(pin: Output<'static>) -> Self {
        Self { pin }
    }
}

impl DigitalOutput for Esp32LedPin {
    type Error = Infallible;

    #[inline]
    fn drive_high(&mut self) -> Result<(), Self::Error> {
        self.pin.set_high();
        Ok(())
    }

    #[inline]
    fn drive_low(&mut self) -> Result<(), Self::Error> {
        self.pin.set_low();
        Ok(())
    }
}

/// Type-erased GPIO input wrapper for the ESP32 `BOOT` user button (`GPIO0`, active-low).
pub struct BootButton {
    pin: Input<'static>,
}

impl BootButton {
    /// Wraps a type-erased `esp_hal::gpio::Input<'static>` driver.
    #[must_use]
    pub const fn new(pin: Input<'static>) -> Self {
        Self { pin }
    }

    /// Reads the logical state of the active-low `BOOT` button (`GPIO0`).
    #[must_use]
    #[inline]
    pub fn sample(&self) -> ButtonState {
        if self.pin.is_low() {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        }
    }
}

//! Board Support Package (BSP) abstractions for the WeMos D1 / LoLin NodeMCU (`WiFi-ESP8266`).
//!
//! Encapsulates hardware-specific pin assignments and active-low electrical wiring so the
//! application layer interacts exclusively with domain types (`StatusLed`, `ButtonState`,
//! and HTTP request buffers).

use blinker_domain::{ButtonState, DigitalOutput};
use embedded_hal::digital::v2::{InputPin, OutputPin};
use embedded_hal::serial::{Read, Write};
use esp8266_hal::gpio::{Floating, Gpio0, Gpio2, Input, Output, PushPull};

/// Wrapper around the WeMos / NodeMCU onboard blue status LED on `GPIO2` (`D4`).
///
/// On the ESP-12E / NodeMCU schematic, the cathode of the onboard blue LED is routed to
/// `GPIO2` (`D4`) and the anode is tied to `3.3V` through a current-limiting resistor.
/// Use this pin with [`blinker_domain::Polarity::ActiveLow`] inside [`blinker_domain::StatusLed`].
pub struct WemosLedPin {
    pin: Gpio2<Output<PushPull>>,
}

impl WemosLedPin {
    /// Wraps a configured `GPIO2` push-pull output pin.
    #[must_use]
    pub const fn new(pin: Gpio2<Output<PushPull>>) -> Self {
        Self { pin }
    }
}

impl DigitalOutput for WemosLedPin {
    type Error = <Gpio2<Output<PushPull>> as OutputPin>::Error;

    #[inline]
    fn drive_high(&mut self) -> Result<(), Self::Error> {
        self.pin.set_high()
    }

    #[inline]
    fn drive_low(&mut self) -> Result<(), Self::Error> {
        self.pin.set_low()
    }
}

/// Hardware abstraction for the onboard `FLASH` user button wired to `GPIO0` (`D3`).
///
/// The NodeMCU / WeMos board pulls `GPIO0` to `3.3V` via an external pull-up resistor
/// and shorts `GPIO0` to `GND` when the `FLASH` tact switch is pressed. This driver
/// translates the active-low electrical level into logical [`ButtonState`] variants.
pub struct FlashButton {
    pin: Gpio0<Input<Floating>>,
}

impl FlashButton {
    /// Creates a new [`FlashButton`] taking ownership of `GPIO0` (`D3`).
    #[must_use]
    pub const fn new(pin: Gpio0<Input<Floating>>) -> Self {
        Self { pin }
    }

    /// Reads the instantaneous logical state of the `FLASH` button.
    ///
    /// # Errors
    ///
    /// Returns the underlying GPIO input error if reading the pin register fails.
    #[inline]
    pub fn sample(&self) -> Result<ButtonState, <Gpio0<Input<Floating>> as InputPin>::Error> {
        if self.pin.is_low()? {
            Ok(ButtonState::Pressed)
        } else {
            Ok(ButtonState::Released)
        }
    }
}

/// Non-blocking line accumulator for reading HTTP-style control requests over UART0 (`115200` baud).
///
/// Because bare-metal `esp8266-hal` does not include Espressif's proprietary 802.11 Wi-Fi
/// binary blobs, this adapter allows the exact same `GET /set?mode=...` commands used by the
/// SoftAP Web UI to be exercised over the Micro-USB serial bridge in pure Rust bare-metal mode.
pub struct SerialCommandBuffer<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> SerialCommandBuffer<N> {
    /// Creates an empty serial command buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [0u8; N],
            len: 0,
        }
    }

    /// Polls a non-blocking `embedded_hal::serial::Read<u8>` peripheral and returns a complete
    /// HTTP request frame once a newline (`\n` or `\r`) is received.
    pub fn poll_byte<R>(&mut self, serial_rx: &mut R) -> Option<&[u8]>
    where
        R: Read<u8>,
    {
        let Ok(byte) = serial_rx.read() else {
            return None;
        };

        if byte == b'\n' || byte == b'\r' {
            if self.len == 0 {
                return None;
            }
            let frame_len = self.len;
            self.len = 0;
            return self.buf.get(..frame_len);
        }

        if let Some(slot) = self.buf.get_mut(self.len) {
            *slot = byte;
            self.len = self.len.saturating_add(1);
        } else {
            // Overflow guard: reset frame cleanly without panicking.
            self.len = 0;
        }

        None
    }
}

/// Writes a byte slice to a blocking/non-blocking UART transmitter without panicking.
pub fn write_serial_bytes<W>(serial_tx: &mut W, bytes: &[u8])
where
    W: Write<u8>,
{
    for &byte in bytes {
        let _ = nb::block!(serial_tx.write(byte));
    }
    let _ = nb::block!(serial_tx.flush());
}

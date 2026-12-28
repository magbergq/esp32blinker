//! Hardware-agnostic LED state and polarity driver.
//!
//! WeMos D1 Mini and LoLin NodeMCU ESP8266 boards wire the onboard blue status LED
//! on `GPIO2` (`D4`) between 3.3V and the MCU pin through a series current-limiting
//! resistor. Driving the pin physically low (`0V`) sinks current and illuminates
//! the LED ([`Polarity::ActiveLow`]), whereas driving it high (`3.3V`) turns it off.
//! [`StatusLed`] encapsulates this hardware inversion so application code always uses
//! [`LedState::On`] and [`LedState::Off`].

/// Logical illumination state of a status LED.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedState {
    /// LED is logically illuminated.
    On,
    /// LED is logically extinguished.
    Off,
}

impl LedState {
    /// Returns the opposite [`LedState`].
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }

    /// Returns `true` when the LED is [`LedState::On`].
    #[must_use]
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// Returns `"on"` or `"off"` for telemetry and JSON responses.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

/// Electrical wiring polarity of an LED connected to a GPIO output pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    /// Driving the pin low (`0V`) turns the LED [`LedState::On`], and driving it high
    /// (`3.3V`) turns it [`LedState::Off`].
    ///
    /// Used by the WeMos D1 / NodeMCU ESP-12E onboard blue LED on `GPIO2` (`D4`),
    /// which is tied to 3.3V via an external pull-up resistor.
    ActiveLow,
    /// Driving the pin high (`3.3V`) turns the LED [`LedState::On`], and driving it low
    /// (`0V`) turns it [`LedState::Off`].
    ///
    /// Used by standard ESP32 DevKitC boards with an active-high onboard LED on `GPIO2`.
    ActiveHigh,
}

/// Domain error returned when driving a GPIO output pin fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedError {
    /// Underlying HAL output pin failed to transition electrical level.
    PinWriteFailed,
}

/// Minimal hardware abstraction for a digital push-pull output pin.
///
/// Decouples `blinker-domain` from specific `embedded-hal` versions so that both
/// `esp8266-hal` (`embedded-hal 0.2`) and `esp-hal` (`embedded-hal 1.0`) can
/// implement this trait without dependency conflicts.
pub trait DigitalOutput {
    /// Hardware error type produced when changing pin state.
    type Error;

    /// Drives the physical pin to a logic high voltage level.
    ///
    /// # Errors
    ///
    /// Returns `Self::Error` if the hardware register write fails.
    fn drive_high(&mut self) -> Result<(), Self::Error>;

    /// Drives the physical pin to a logic low voltage level.
    ///
    /// # Errors
    ///
    /// Returns `Self::Error` if the hardware register write fails.
    fn drive_low(&mut self) -> Result<(), Self::Error>;
}

/// Zero-cost adapter wrapping a concrete HAL output pin to implement [`DigitalOutput`].
#[derive(Debug)]
pub struct OutputPinAdapter<P> {
    pin: P,
}

impl<P> OutputPinAdapter<P> {
    /// Wraps a concrete HAL pin in an [`OutputPinAdapter`].
    #[must_use]
    pub const fn new(pin: P) -> Self {
        Self { pin }
    }

    /// Consumes the adapter and returns the inner pin.
    #[must_use]
    pub fn into_inner(self) -> P {
        self.pin
    }

    /// Borrows the inner pin mutably.
    pub fn inner_mut(&mut self) -> &mut P {
        &mut self.pin
    }
}

/// Polarity-aware status LED driver.
#[derive(Debug)]
pub struct StatusLed<P> {
    pin: P,
    polarity: Polarity,
    current: LedState,
}

impl<P: DigitalOutput> StatusLed<P> {
    /// Initializes the status LED and immediately drives it to `initial`.
    ///
    /// # Errors
    ///
    /// Returns `P::Error` if setting the initial pin state fails.
    pub fn new(pin: P, polarity: Polarity, initial: LedState) -> Result<Self, P::Error> {
        let mut led = Self {
            pin,
            polarity,
            current: initial,
        };
        led.set(initial)?;
        Ok(led)
    }

    /// Sets the logical illumination state of the LED, automatically applying
    /// [`Polarity`] inversion for active-low hardware.
    ///
    /// # Errors
    ///
    /// Returns `P::Error` if the underlying GPIO write fails.
    pub fn set(&mut self, state: LedState) -> Result<(), P::Error> {
        match (self.polarity, state) {
            (Polarity::ActiveLow, LedState::On) | (Polarity::ActiveHigh, LedState::Off) => {
                self.pin.drive_low()?;
            }
            (Polarity::ActiveLow, LedState::Off) | (Polarity::ActiveHigh, LedState::On) => {
                self.pin.drive_high()?;
            }
        }
        self.current = state;
        Ok(())
    }

    /// Toggles the LED between [`LedState::On`] and [`LedState::Off`] and returns the new state.
    ///
    /// # Errors
    ///
    /// Returns `P::Error` if the underlying GPIO write fails.
    pub fn toggle(&mut self) -> Result<LedState, P::Error> {
        let next = self.current.toggle();
        self.set(next)?;
        Ok(next)
    }

    /// Returns the last commanded logical [`LedState`].
    #[must_use]
    pub const fn state(&self) -> LedState {
        self.current
    }

    /// Returns the configured [`Polarity`] of this LED.
    #[must_use]
    pub const fn polarity(&self) -> Polarity {
        self.polarity
    }

    /// Releases the underlying output pin.
    #[must_use]
    pub fn into_inner(self) -> P {
        self.pin
    }
}

//! Deterministic mechanical switch debouncer for the onboard `FLASH` (`GPIO0`) button.
//!
//! Tactile push buttons on NodeMCU ESP8266 (`GPIO0` / `D3`, wired active-low with pull-up)
//! and ESP32 (`GPIO0` `BOOT`) exhibit 5–30 ms of contact bounce when pressed or released.
//! [`Debouncer`] requires a candidate input state to remain stable for at least
//! `threshold` milliseconds before emitting a [`ButtonEvent`].

use crate::mode::Milliseconds;

/// Instantaneous or debounced logical state of a push button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    /// Button is physically depressed (active).
    Pressed,
    /// Button is at rest (unpressed).
    Released,
}

/// Edge transition emitted once a button state change has settled past the debounce window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonEvent {
    /// Button transitioned stably from [`ButtonState::Released`] to [`ButtonState::Pressed`].
    Pressed,
    /// Button transitioned stably from [`ButtonState::Pressed`] to [`ButtonState::Released`].
    Released,
}

/// Time-based mechanical contact bounce filter using saturating millisecond math.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Debouncer {
    stable: ButtonState,
    candidate: ButtonState,
    stable_elapsed: Milliseconds,
    threshold: Milliseconds,
}

impl Debouncer {
    /// Default debounce settling window (40 ms).
    pub const DEFAULT_THRESHOLD: Milliseconds = Milliseconds::from_ms(40);

    /// Creates a new [`Debouncer`] starting in [`ButtonState::Released`] with the given threshold.
    #[must_use]
    pub const fn new(threshold: Milliseconds) -> Self {
        Self {
            stable: ButtonState::Released,
            candidate: ButtonState::Released,
            stable_elapsed: Milliseconds::ZERO,
            threshold,
        }
    }

    /// Creates a [`Debouncer`] with [`Self::DEFAULT_THRESHOLD`] (40 ms).
    #[must_use]
    pub const fn default_button() -> Self {
        Self::new(Self::DEFAULT_THRESHOLD)
    }

    /// Returns the currently accepted stable [`ButtonState`].
    #[must_use]
    pub const fn state(&self) -> ButtonState {
        self.stable
    }

    /// Feeds a sampled [`ButtonState`] after `elapsed` time since the previous sample.
    ///
    /// Returns `Some(ButtonEvent)` exactly once when a new state has remained unbroken
    /// for at least `self.threshold`.
    #[must_use]
    pub fn update(&mut self, sampled: ButtonState, elapsed: Milliseconds) -> Option<ButtonEvent> {
        if sampled != self.candidate {
            self.candidate = sampled;
            self.stable_elapsed = Milliseconds::ZERO;
            return None;
        }

        if self.candidate == self.stable {
            self.stable_elapsed = Milliseconds::ZERO;
            return None;
        }

        self.stable_elapsed = self.stable_elapsed.saturating_add(elapsed);
        if self.stable_elapsed.as_u32() < self.threshold.as_u32() {
            return None;
        }

        self.stable = self.candidate;
        self.stable_elapsed = Milliseconds::ZERO;
        match self.stable {
            ButtonState::Pressed => Some(ButtonEvent::Pressed),
            ButtonState::Released => Some(ButtonEvent::Released),
        }
    }
}

impl Default for Debouncer {
    fn default() -> Self {
        Self::default_button()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_transient_contact_bounce() {
        let mut debouncer = Debouncer::new(Milliseconds::from_ms(40));
        assert_eq!(debouncer.state(), ButtonState::Released);

        // Initial contact bounce: pressed for 15ms, bounces back to released
        assert_eq!(
            debouncer.update(ButtonState::Pressed, Milliseconds::from_ms(0)),
            None
        );
        assert_eq!(
            debouncer.update(ButtonState::Pressed, Milliseconds::from_ms(15)),
            None
        );
        assert_eq!(
            debouncer.update(ButtonState::Released, Milliseconds::from_ms(5)),
            None
        );
        assert_eq!(debouncer.state(), ButtonState::Released);
    }

    #[test]
    fn emits_pressed_and_released_once_stable() {
        let mut debouncer = Debouncer::new(Milliseconds::from_ms(40));

        // Transition to Pressed and hold for 20ms + 20ms = 40ms
        assert_eq!(
            debouncer.update(ButtonState::Pressed, Milliseconds::from_ms(10)),
            None
        );
        assert_eq!(
            debouncer.update(ButtonState::Pressed, Milliseconds::from_ms(20)),
            None
        );
        assert_eq!(
            debouncer.update(ButtonState::Pressed, Milliseconds::from_ms(20)),
            Some(ButtonEvent::Pressed)
        );
        assert_eq!(debouncer.state(), ButtonState::Pressed);

        // Holding Pressed does not re-emit
        assert_eq!(
            debouncer.update(ButtonState::Pressed, Milliseconds::from_ms(100)),
            None
        );

        // Release and hold for 40ms
        assert_eq!(
            debouncer.update(ButtonState::Released, Milliseconds::from_ms(10)),
            None
        );
        assert_eq!(
            debouncer.update(ButtonState::Released, Milliseconds::from_ms(40)),
            Some(ButtonEvent::Released)
        );
        assert_eq!(debouncer.state(), ButtonState::Released);
    }
}

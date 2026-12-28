//! Domain types for durations, pulse bounds, and LED blink modes.
//!
//! Avoids primitive obsession (`C-NEWTYPE`) by wrapping raw millisecond counts
//! in strongly typed [`Milliseconds`] and [`PulseDuration`] values with
//! saturating and clamped arithmetic.

/// Elapsed or target time duration in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Milliseconds(u32);

impl Milliseconds {
    /// Zero milliseconds.
    pub const ZERO: Self = Self(0);

    /// Creates a [`Milliseconds`] value from a raw millisecond count.
    #[must_use]
    pub const fn from_ms(ms: u32) -> Self {
        Self(ms)
    }

    /// Returns the underlying millisecond value as a `u32`.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// Adds two durations using saturating arithmetic to prevent timer overflow.
    #[must_use]
    pub const fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// Subtracts `rhs` from `self`, saturating at [`Milliseconds::ZERO`].
    #[must_use]
    pub const fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }
}

/// A clamped pulse duration guaranteed to stay within `[MIN_MS, MAX_MS]`.
///
/// Prevents zero-millisecond tight toggle loops or multi-hour stalls when
/// accepting user-supplied timing parameters over the Wi-Fi web interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PulseDuration(u32);

impl PulseDuration {
    /// Minimum allowed pulse duration (20 ms) to keep blinks visible and avoid bus saturation.
    pub const MIN_MS: u32 = 20;
    /// Maximum allowed pulse duration (60,000 ms / 1 minute).
    pub const MAX_MS: u32 = 60_000;
    /// Default adjustable pulse duration (500 ms).
    pub const DEFAULT_MS: u32 = 500;
    /// Default [`PulseDuration`] constant (500 ms).
    pub const DEFAULT: Self = Self(Self::DEFAULT_MS);

    /// Creates a [`PulseDuration`] clamped to `[Self::MIN_MS, Self::MAX_MS]`.
    #[must_use]
    pub const fn new_clamped(ms: u32) -> Self {
        if ms < Self::MIN_MS {
            Self(Self::MIN_MS)
        } else if ms > Self::MAX_MS {
            Self(Self::MAX_MS)
        } else {
            Self(ms)
        }
    }

    /// Returns the clamped duration as [`Milliseconds`].
    #[must_use]
    pub const fn as_ms(self) -> Milliseconds {
        Milliseconds::from_ms(self.0)
    }

    /// Returns the clamped duration as a raw `u32` in milliseconds.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

impl Default for PulseDuration {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Operating mode of the onboard status LED blinker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlinkMode {
    /// LED held continuously off.
    Off,
    /// Symmetric slow blink (1000 ms ON, 1000 ms OFF).
    Slow,
    /// Symmetric fast blink (150 ms ON, 150 ms OFF).
    Fast,
    /// International Morse distress signal (`... --- ...`):
    /// 3 short dits (200 ms ON / 200 ms OFF), 3 long dahs (600 ms ON / 200 ms OFF),
    /// 3 short dits (200 ms ON), and a 1400 ms inter-word silence.
    Sos,
    /// User-configurable ON and OFF pulse durations.
    Adjustable {
        /// Duration the LED remains illuminated per cycle.
        on_time: PulseDuration,
        /// Duration the LED remains dark per cycle.
        off_time: PulseDuration,
    },
    /// Progressive deceleration: starts at 100 ms ON/OFF and increases by 100 ms
    /// each full cycle up to 1500 ms, then wraps back to 100 ms.
    Slowdown,
    /// Progressive acceleration: starts at 1500 ms ON/OFF and decreases by 100 ms
    /// each full cycle down to 100 ms, then wraps back to 1500 ms.
    Speedup,
}

impl BlinkMode {
    /// Slow mode phase duration (1000 ms).
    pub const SLOW_MS: u32 = 1_000;
    /// Fast mode phase duration (150 ms).
    pub const FAST_MS: u32 = 150;
    /// Minimum ramp step duration for [`BlinkMode::Slowdown`] and [`BlinkMode::Speedup`] (100 ms).
    pub const RAMP_MIN_MS: u32 = 100;
    /// Maximum ramp step duration for [`BlinkMode::Slowdown`] and [`BlinkMode::Speedup`] (1500 ms).
    pub const RAMP_MAX_MS: u32 = 1_500;
    /// Ramp increment/decrement per full cycle (100 ms).
    pub const RAMP_STEP_MS: u32 = 100;

    /// Returns an [`BlinkMode::Adjustable`] mode initialized to 500 ms ON / 500 ms OFF.
    #[must_use]
    pub const fn default_adjustable() -> Self {
        Self::Adjustable {
            on_time: PulseDuration::DEFAULT,
            off_time: PulseDuration::DEFAULT,
        }
    }

    /// Cycles to the next mode when the physical board button (`FLASH` / `GPIO0`) is pressed.
    #[must_use]
    pub const fn next_preset(self) -> Self {
        match self {
            Self::Slow => Self::Fast,
            Self::Fast => Self::Sos,
            Self::Sos => Self::default_adjustable(),
            Self::Adjustable { .. } => Self::Slowdown,
            Self::Slowdown => Self::Speedup,
            Self::Speedup => Self::Off,
            Self::Off => Self::Slow,
        }
    }

    /// Returns the URL/API identifier slug for this mode.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Slow => "slow",
            Self::Fast => "fast",
            Self::Sos => "sos",
            Self::Adjustable { .. } => "adjustable",
            Self::Slowdown => "slowdown",
            Self::Speedup => "speedup",
        }
    }

    /// Returns the human-readable title for the web control panel.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Shut Off (LED Off)",
            Self::Slow => "Slow Blink (1000 ms)",
            Self::Fast => "Fast Blink (150 ms)",
            Self::Sos => "SOS Morse (... --- ...)",
            Self::Adjustable { .. } => "Adjustable Timing",
            Self::Slowdown => "Slowdown Ramp (100 -> 1500 ms)",
            Self::Speedup => "Speedup Ramp (1500 -> 100 ms)",
        }
    }

    /// Parses a mode slug and optional adjustable durations into a [`BlinkMode`].
    #[must_use]
    pub fn from_slug(slug: &str, on_ms: Option<u32>, off_ms: Option<u32>) -> Option<Self> {
        if slug.eq_ignore_ascii_case("off") {
            Some(Self::Off)
        } else if slug.eq_ignore_ascii_case("slow") {
            Some(Self::Slow)
        } else if slug.eq_ignore_ascii_case("fast") {
            Some(Self::Fast)
        } else if slug.eq_ignore_ascii_case("sos") {
            Some(Self::Sos)
        } else if slug.eq_ignore_ascii_case("adjustable") {
            let on_time = PulseDuration::new_clamped(on_ms.unwrap_or(PulseDuration::DEFAULT_MS));
            let off_time = PulseDuration::new_clamped(off_ms.unwrap_or(PulseDuration::DEFAULT_MS));
            Some(Self::Adjustable { on_time, off_time })
        } else if slug.eq_ignore_ascii_case("slowdown") {
            Some(Self::Slowdown)
        } else if slug.eq_ignore_ascii_case("speedup") {
            Some(Self::Speedup)
        } else {
            None
        }
    }
}

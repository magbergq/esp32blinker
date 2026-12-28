//! Deterministic state machine scheduling LED blink patterns.
//!
//! [`BlinkScheduler`] advances through the active [`BlinkMode`] using saturating
//! and checked millisecond arithmetic without dynamic memory allocation, floating-point
//! math, or panicking slice indexing.

use crate::led::LedState;
use crate::mode::{BlinkMode, Milliseconds};

/// A single phase in the Morse SOS sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SosPhase {
    state: LedState,
    duration_ms: u32,
}

/// Complete 18-step International Morse Code `SOS` (`... --- ...`) table:
/// 3 short dits (200 ms ON / 200 ms OFF), 3 long dahs (600 ms ON / 200 ms OFF),
/// 3 short dits (200 ms ON / 200 ms OFF), ending with a 1400 ms word silence.
const SOS_SEQUENCE: [SosPhase; 18] = [
    // S: ...
    SosPhase {
        state: LedState::On,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::On,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::On,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    // O: ---
    SosPhase {
        state: LedState::On,
        duration_ms: 600,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::On,
        duration_ms: 600,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::On,
        duration_ms: 600,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    // S: ... + 1400 ms inter-word silence
    SosPhase {
        state: LedState::On,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::On,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::On,
        duration_ms: 200,
    },
    SosPhase {
        state: LedState::Off,
        duration_ms: 1_400,
    },
];

/// Deterministic non-blocking LED blink state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlinkScheduler {
    mode: BlinkMode,
    led_state: LedState,
    phase_elapsed: Milliseconds,
    sos_index: usize,
    ramp_ms: u32,
}

impl BlinkScheduler {
    /// Creates a new [`BlinkScheduler`] initialized to `initial_mode`.
    #[must_use]
    pub const fn new(initial_mode: BlinkMode) -> Self {
        let initial_led = match initial_mode {
            BlinkMode::Off => LedState::Off,
            BlinkMode::Slow
            | BlinkMode::Fast
            | BlinkMode::Sos
            | BlinkMode::Adjustable { .. }
            | BlinkMode::Slowdown
            | BlinkMode::Speedup => LedState::On,
        };
        let initial_ramp = match initial_mode {
            BlinkMode::Speedup => BlinkMode::RAMP_MAX_MS,
            _ => BlinkMode::RAMP_MIN_MS,
        };

        Self {
            mode: initial_mode,
            led_state: initial_led,
            phase_elapsed: Milliseconds::ZERO,
            sos_index: 0,
            ramp_ms: initial_ramp,
        }
    }

    /// Returns the currently active [`BlinkMode`].
    #[must_use]
    pub const fn mode(&self) -> BlinkMode {
        self.mode
    }

    /// Returns the current logical [`LedState`] output of the scheduler.
    #[must_use]
    pub const fn led_state(&self) -> LedState {
        self.led_state
    }

    /// Returns the current `(on_duration, off_duration)` in [`Milliseconds`] for telemetry/UI display.
    #[must_use]
    pub const fn current_phase_durations(&self) -> (Milliseconds, Milliseconds) {
        match self.mode {
            BlinkMode::Off => (Milliseconds::ZERO, Milliseconds::ZERO),
            BlinkMode::Slow => (
                Milliseconds::from_ms(BlinkMode::SLOW_MS),
                Milliseconds::from_ms(BlinkMode::SLOW_MS),
            ),
            BlinkMode::Fast => (
                Milliseconds::from_ms(BlinkMode::FAST_MS),
                Milliseconds::from_ms(BlinkMode::FAST_MS),
            ),
            BlinkMode::Sos => (Milliseconds::from_ms(200), Milliseconds::from_ms(600)),
            BlinkMode::Adjustable { on_time, off_time } => (on_time.as_ms(), off_time.as_ms()),
            BlinkMode::Slowdown | BlinkMode::Speedup => (
                Milliseconds::from_ms(self.ramp_ms),
                Milliseconds::from_ms(self.ramp_ms),
            ),
        }
    }

    /// Switches to `mode` and resets phase counters to the start of the pattern.
    pub fn set_mode(&mut self, mode: BlinkMode) {
        *self = Self::new(mode);
    }

    /// Advances the state machine by `elapsed` milliseconds and returns the updated [`LedState`].
    pub fn tick(&mut self, elapsed: Milliseconds) -> LedState {
        if matches!(self.mode, BlinkMode::Off) {
            self.led_state = LedState::Off;
            self.phase_elapsed = Milliseconds::ZERO;
            return self.led_state;
        }

        let mut remaining = self.phase_elapsed.saturating_add(elapsed).as_u32();

        // Bound iteration count so even huge `elapsed` inputs terminate deterministically.
        for _ in 0..64 {
            let target_ms = self.current_step_target_ms();
            if remaining < target_ms || target_ms == 0 {
                break;
            }
            remaining = remaining.saturating_sub(target_ms);
            self.advance_one_phase();
        }

        self.phase_elapsed = Milliseconds::from_ms(remaining);
        self.led_state
    }

    const fn current_step_target_ms(&self) -> u32 {
        match self.mode {
            BlinkMode::Off => 0,
            BlinkMode::Slow => BlinkMode::SLOW_MS,
            BlinkMode::Fast => BlinkMode::FAST_MS,
            BlinkMode::Sos => match self.sos_index {
                6 | 8 | 10 => 600,
                17 => 1_400,
                _ => 200,
            },
            BlinkMode::Adjustable { on_time, off_time } => match self.led_state {
                LedState::On => on_time.as_u32(),
                LedState::Off => off_time.as_u32(),
            },
            BlinkMode::Slowdown | BlinkMode::Speedup => self.ramp_ms,
        }
    }

    fn advance_one_phase(&mut self) {
        match self.mode {
            BlinkMode::Off => {
                self.led_state = LedState::Off;
            }
            BlinkMode::Slow | BlinkMode::Fast | BlinkMode::Adjustable { .. } => {
                self.led_state = self.led_state.toggle();
            }
            BlinkMode::Sos => {
                let next_index = self.sos_index.saturating_add(1);
                if let Some(phase) = SOS_SEQUENCE.get(next_index) {
                    self.sos_index = next_index;
                    self.led_state = phase.state;
                } else {
                    self.sos_index = 0;
                    self.led_state = LedState::On;
                }
            }
            BlinkMode::Slowdown => {
                if self.led_state.is_on() {
                    self.led_state = LedState::Off;
                } else {
                    self.led_state = LedState::On;
                    let next_ms = self.ramp_ms.saturating_add(BlinkMode::RAMP_STEP_MS);
                    self.ramp_ms = if next_ms > BlinkMode::RAMP_MAX_MS {
                        BlinkMode::RAMP_MIN_MS
                    } else {
                        next_ms
                    };
                }
            }
            BlinkMode::Speedup => {
                if self.led_state.is_on() {
                    self.led_state = LedState::Off;
                } else {
                    self.led_state = LedState::On;
                    let next_ms = self.ramp_ms.saturating_sub(BlinkMode::RAMP_STEP_MS);
                    self.ramp_ms = if next_ms < BlinkMode::RAMP_MIN_MS {
                        BlinkMode::RAMP_MAX_MS
                    } else {
                        next_ms
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::PulseDuration;

    #[test]
    fn off_mode_stays_off_indefinitely() {
        let mut sched = BlinkScheduler::new(BlinkMode::Off);
        assert_eq!(sched.led_state(), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(500)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(10_000)), LedState::Off);
    }

    #[test]
    fn slow_and_fast_modes_toggle_at_exact_boundaries() {
        let mut sched = BlinkScheduler::new(BlinkMode::Slow);
        assert_eq!(sched.led_state(), LedState::On);
        assert_eq!(sched.tick(Milliseconds::from_ms(999)), LedState::On);
        assert_eq!(sched.tick(Milliseconds::from_ms(1)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(1_000)), LedState::On);

        sched.set_mode(BlinkMode::Fast);
        assert_eq!(sched.led_state(), LedState::On);
        assert_eq!(sched.tick(Milliseconds::from_ms(149)), LedState::On);
        assert_eq!(sched.tick(Milliseconds::from_ms(1)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(150)), LedState::On);
    }

    #[test]
    fn sos_mode_follows_morse_code_sequence() {
        let mut sched = BlinkScheduler::new(BlinkMode::Sos);
        // 3 dits: 3 * (200ms On + 200ms Off) = 1200ms
        for _ in 0..3 {
            assert_eq!(sched.led_state(), LedState::On);
            assert_eq!(sched.tick(Milliseconds::from_ms(200)), LedState::Off);
            assert_eq!(sched.tick(Milliseconds::from_ms(200)), LedState::On);
        }
        // 3 dahs: 3 * (600ms On + 200ms Off)
        for _ in 0..3 {
            assert_eq!(sched.led_state(), LedState::On);
            assert_eq!(sched.tick(Milliseconds::from_ms(599)), LedState::On);
            assert_eq!(sched.tick(Milliseconds::from_ms(1)), LedState::Off);
            assert_eq!(sched.tick(Milliseconds::from_ms(200)), LedState::On);
        }
        // Final 3 dits: first 2 have 200ms gap, 3rd has 1400ms word gap
        for _ in 0..2 {
            assert_eq!(sched.led_state(), LedState::On);
            assert_eq!(sched.tick(Milliseconds::from_ms(200)), LedState::Off);
            assert_eq!(sched.tick(Milliseconds::from_ms(200)), LedState::On);
        }
        // 3rd final dit -> 1400ms word silence -> wraps to On
        assert_eq!(sched.tick(Milliseconds::from_ms(200)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(1_399)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(1)), LedState::On);
    }

    #[test]
    fn adjustable_mode_respects_asymmetric_clamped_durations() {
        let mode = BlinkMode::Adjustable {
            on_time: PulseDuration::new_clamped(5), // clamps to 20ms
            off_time: PulseDuration::new_clamped(300),
        };
        let mut sched = BlinkScheduler::new(mode);
        assert_eq!(sched.led_state(), LedState::On);
        assert_eq!(sched.tick(Milliseconds::from_ms(19)), LedState::On);
        assert_eq!(sched.tick(Milliseconds::from_ms(1)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(299)), LedState::Off);
        assert_eq!(sched.tick(Milliseconds::from_ms(1)), LedState::On);
    }

    #[test]
    fn slowdown_and_speedup_ramp_and_wrap_cleanly() {
        let mut slowdown = BlinkScheduler::new(BlinkMode::Slowdown);
        for expected_ms in (100..=1_500).step_by(100) {
            assert_eq!(
                slowdown.current_phase_durations().0,
                Milliseconds::from_ms(expected_ms)
            );
            assert_eq!(
                slowdown.tick(Milliseconds::from_ms(expected_ms)),
                LedState::Off
            );
            assert_eq!(
                slowdown.tick(Milliseconds::from_ms(expected_ms)),
                LedState::On
            );
        }
        // Wraps back to 100ms
        assert_eq!(
            slowdown.current_phase_durations().0,
            Milliseconds::from_ms(100)
        );

        let mut speedup = BlinkScheduler::new(BlinkMode::Speedup);
        for step in 0..15 {
            let expected_ms = 1_500 - (step * 100);
            assert_eq!(
                speedup.current_phase_durations().0,
                Milliseconds::from_ms(expected_ms)
            );
            assert_eq!(
                speedup.tick(Milliseconds::from_ms(expected_ms)),
                LedState::Off
            );
            assert_eq!(
                speedup.tick(Milliseconds::from_ms(expected_ms)),
                LedState::On
            );
        }
        // Wraps back to 1500ms
        assert_eq!(
            speedup.current_phase_durations().0,
            Milliseconds::from_ms(1_500)
        );
    }
}

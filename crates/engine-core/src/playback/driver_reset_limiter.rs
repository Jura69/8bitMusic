// SPDX-License-Identifier: GPL-3.0-or-later

//! Sliding-window limiter for `DriverResetRequest` events in `PlayerCore` (`> 3` resets within
//! a 10 s window stops recovery and transitions to `OutputError::DriverResetLoop`).

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Rolling time window for counting consecutive driver reset requests (`10 s`).
pub const DRIVER_RESET_WINDOW: Duration = Duration::from_secs(10);

/// Maximum number of `DriverResetRequest` recoveries permitted inside [`DRIVER_RESET_WINDOW`].
pub const MAX_DRIVER_RESETS_IN_WINDOW: usize = 3;

/// Injectable clock function returning the current monotonic `Instant`.
pub type ResetClockFn = Arc<dyn Fn() -> Instant + Send + Sync>;

/// Sliding-window limiter tracking `DriverResetRequest` timestamps with an injectable clock.
#[derive(Clone)]
pub struct DriverResetLimiter {
    timestamps: VecDeque<Instant>,
    window: Duration,
    max_resets: usize,
    clock: ResetClockFn,
}

impl Default for DriverResetLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl DriverResetLimiter {
    /// Creates a limiter with [`DRIVER_RESET_WINDOW`] (`10 s`), [`MAX_DRIVER_RESETS_IN_WINDOW`] (`3`),
    /// and the system monotonic clock (`Instant::now`).
    #[must_use]
    pub fn new() -> Self {
        Self::with_clock(Instant::now)
    }

    /// Creates a limiter with a custom clock for deterministic unit and integration testing.
    #[must_use]
    pub fn with_clock(clock: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        Self {
            timestamps: VecDeque::with_capacity(MAX_DRIVER_RESETS_IN_WINDOW + 1),
            window: DRIVER_RESET_WINDOW,
            max_resets: MAX_DRIVER_RESETS_IN_WINDOW,
            clock: Arc::new(clock),
        }
    }

    /// Records a reset at the current clock instant.
    /// Returns `true` if recovery may proceed (`<= 3` resets in the last `10 s`), or `false`
    /// when the threshold is exceeded (`> 3` resets in `10 s` → `OutputError::DriverResetLoop`).
    pub fn record_reset(&mut self) -> bool {
        let now = (self.clock)();
        self.record_reset_at(now)
    }

    /// Records a reset at an explicit `now` timestamp.
    pub fn record_reset_at(&mut self, now: Instant) -> bool {
        while let Some(&oldest) = self.timestamps.front() {
            if now.saturating_duration_since(oldest) > self.window {
                self.timestamps.pop_front();
            } else {
                break;
            }
        }
        self.timestamps.push_back(now);
        self.timestamps.len() <= self.max_resets
    }

    /// Clears all recorded reset timestamps.
    pub fn clear(&mut self) {
        self.timestamps.clear();
    }

    /// Returns the number of reset timestamps currently inside the active window.
    #[must_use]
    pub fn count_in_window(&self) -> usize {
        self.timestamps.len()
    }
}

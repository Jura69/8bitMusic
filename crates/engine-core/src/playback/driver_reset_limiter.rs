// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DRIVER_RESET_WINDOW: Duration = Duration::from_secs(10);

pub const MAX_DRIVER_RESETS_IN_WINDOW: usize = 3;

pub type ResetClockFn = Arc<dyn Fn() -> Instant + Send + Sync>;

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
    #[must_use]
    pub fn new() -> Self {
        Self::with_clock(Instant::now)
    }

    #[must_use]
    pub fn with_clock(clock: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        Self {
            timestamps: VecDeque::with_capacity(MAX_DRIVER_RESETS_IN_WINDOW + 1),
            window: DRIVER_RESET_WINDOW,
            max_resets: MAX_DRIVER_RESETS_IN_WINDOW,
            clock: Arc::new(clock),
        }
    }

    pub fn record_reset(&mut self) -> bool {
        let now = (self.clock)();
        self.record_reset_at(now)
    }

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

    pub fn clear(&mut self) {
        self.timestamps.clear();
    }

    #[must_use]
    pub fn count_in_window(&self) -> usize {
        self.timestamps.len()
    }
}

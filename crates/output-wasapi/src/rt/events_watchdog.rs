// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::OutputErrorFlags;

pub const FIRST_EVENT_GRACE_MS: u32 = 2_000;

pub const STEADY_STATE_MAX_TIMEOUTS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogDecision {
    ContinueWaiting,
    QueryClockAfterGrace,
    SteadyStateStalled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventsWatchdog {
    first_event_received: bool,
    elapsed_before_first_event_ms: u32,
    steady_timeouts: u32,
    grace_ms: u32,
    initial_clock_pos: u64,
}

impl EventsWatchdog {
    #[inline]
    #[must_use]
    pub const fn new(initial_clock_pos: u64) -> Self {
        Self::with_grace_ms(FIRST_EVENT_GRACE_MS, initial_clock_pos)
    }

    #[inline]
    #[must_use]
    pub const fn with_grace_ms(grace_ms: u32, initial_clock_pos: u64) -> Self {
        Self {
            first_event_received: false,
            elapsed_before_first_event_ms: 0,
            steady_timeouts: 0,
            grace_ms,
            initial_clock_pos,
        }
    }

    #[inline]
    #[must_use]
    pub const fn first_event_received(&self) -> bool {
        self.first_event_received
    }

    #[inline]
    pub fn reset(&mut self, initial_clock_pos: u64) {
        self.first_event_received = false;
        self.elapsed_before_first_event_ms = 0;
        self.steady_timeouts = 0;
        self.initial_clock_pos = initial_clock_pos;
    }

    #[inline]
    pub fn on_event_fired(&mut self) {
        self.first_event_received = true;
        self.steady_timeouts = 0;
    }

    #[inline]
    pub fn on_timeout(&mut self, wait_ms: u32) -> WatchdogDecision {
        if !self.first_event_received {
            self.elapsed_before_first_event_ms =
                self.elapsed_before_first_event_ms.saturating_add(wait_ms);
            if self.elapsed_before_first_event_ms >= self.grace_ms {
                WatchdogDecision::QueryClockAfterGrace
            } else {
                WatchdogDecision::ContinueWaiting
            }
        } else {
            self.steady_timeouts = self.steady_timeouts.saturating_add(1);
            if self.steady_timeouts >= STEADY_STATE_MAX_TIMEOUTS {
                WatchdogDecision::SteadyStateStalled
            } else {
                WatchdogDecision::ContinueWaiting
            }
        }
    }

    #[inline]
    #[must_use]
    pub const fn classify_after_grace(&self, current_clock_pos: Option<u64>) -> u32 {
        match current_clock_pos {
            Some(pos) if pos > self.initial_clock_pos => OutputErrorFlags::EventsNotFiring,
            _ => OutputErrorFlags::RtStalled,
        }
    }
}

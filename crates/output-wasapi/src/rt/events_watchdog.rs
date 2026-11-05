// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time watchdog for WASAPI event-driven buffer notifications (`rt/` zone: zero heap
//! allocation, zero locks, zero I/O, zero panics, integer-only arithmetic).
//!
//! Grants a 2-second grace window (`FIRST_EVENT_GRACE_MS`) for the first buffer event after
//! `IAudioClient::Start`. If the grace window expires without any event firing:
//! - If `IAudioClock::GetPosition` (from the `AudioClock` acquired at session init) has advanced
//!   beyond its initial position, sets `OutputErrorFlags::EventsNotFiring` (broken event-driven
//!   transport, non-recoverable).
//! - If the clock position has not advanced, sets `OutputErrorFlags::RtStalled`.
//!
//! Once at least one buffer event has fired (`first_event_received == true`), enforces the
//! steady-state stall threshold (`STEADY_STATE_MAX_TIMEOUTS = 3` consecutive `wait_ms` timeouts).

use bitmusic_engine_core::OutputErrorFlags;

/// Grace window (in milliseconds) after `Start` before declaring missing initial buffer events.
pub const FIRST_EVENT_GRACE_MS: u32 = 2_000;

/// Consecutive `wait_for_event` timeouts allowed after the first event has been received.
pub const STEADY_STATE_MAX_TIMEOUTS: u32 = 3;

/// Action returned by `EventsWatchdog::on_timeout` on the RT render loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogDecision {
    /// Keep waiting for the next event cycle.
    ContinueWaiting,
    /// Grace window for the first event has expired; query the pre-acquired `AudioClock` position
    /// and classify via `EventsWatchdog::classify_after_grace`.
    QueryClockAfterGrace,
    /// Steady-state stream stalled after previously receiving buffer events (`RtStalled`).
    SteadyStateStalled,
}

/// Real-time event watchdog state machine owned by the WASAPI RT thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventsWatchdog {
    first_event_received: bool,
    elapsed_before_first_event_ms: u32,
    steady_timeouts: u32,
    grace_ms: u32,
    initial_clock_pos: u64,
}

impl EventsWatchdog {
    /// Creates a new watchdog at stream start with the default 2-second grace window.
    #[inline]
    #[must_use]
    pub const fn new(initial_clock_pos: u64) -> Self {
        Self::with_grace_ms(FIRST_EVENT_GRACE_MS, initial_clock_pos)
    }

    /// Creates a new watchdog with a custom `grace_ms` window (used by deterministic tests).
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

    /// Returns `true` if at least one buffer event has been received since stream start.
    #[inline]
    #[must_use]
    pub const fn first_event_received(&self) -> bool {
        self.first_event_received
    }

    /// Resets the watchdog state when the stream is stopped or flushed.
    #[inline]
    pub fn reset(&mut self, initial_clock_pos: u64) {
        self.first_event_received = false;
        self.elapsed_before_first_event_ms = 0;
        self.steady_timeouts = 0;
        self.initial_clock_pos = initial_clock_pos;
    }

    /// Records that a buffer event fired on time.
    #[inline]
    pub fn on_event_fired(&mut self) {
        self.first_event_received = true;
        self.steady_timeouts = 0;
    }

    /// Records a `wait_for_event(wait_ms)` timeout while the stream is running.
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

    /// Classifies a first-event grace expiration using the current `IAudioClock::GetPosition`
    /// reading: returns `OutputErrorFlags::EventsNotFiring` if the hardware clock advanced
    /// without firing events, or `OutputErrorFlags::RtStalled` if the clock stood still.
    #[inline]
    #[must_use]
    pub const fn classify_after_grace(&self, current_clock_pos: Option<u64>) -> u32 {
        match current_clock_pos {
            Some(pos) if pos > self.initial_clock_pos => OutputErrorFlags::EventsNotFiring,
            _ => OutputErrorFlags::RtStalled,
        }
    }
}

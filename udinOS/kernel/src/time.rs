// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use core::sync::atomic::{AtomicU64, Ordering};

const PIT_INPUT_FREQUENCY_HZ: u64 = 1_193_182;
pub(crate) const PIT_TICK_DIVISOR: u32 = 1_193_182 / 100;
const NANOS_PER_SECOND: u128 = 1_000_000_000;
const NANOS_PER_MILLISECOND: u128 = 1_000_000;

static PIT_TICKS: AtomicU64 = AtomicU64::new(0);

pub(crate) struct MonotonicSnapshot {
    pub(crate) pit_ticks: u64,
    pub(crate) milliseconds: u64,
}

pub(crate) fn on_pit_tick() -> u64 {
    let previous = PIT_TICKS
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |ticks| {
            Some(ticks.saturating_add(1))
        })
        .unwrap_or(u64::MAX);
    previous.saturating_add(1)
}

pub(crate) fn monotonic_snapshot() -> MonotonicSnapshot {
    let pit_ticks = PIT_TICKS.load(Ordering::Relaxed);
    MonotonicSnapshot {
        pit_ticks,
        milliseconds: milliseconds_from_pit_ticks(pit_ticks),
    }
}

fn milliseconds_from_pit_ticks(pit_ticks: u64) -> u64 {
    let elapsed_nanoseconds =
        u128::from(pit_ticks) * u128::from(PIT_TICK_DIVISOR) * NANOS_PER_SECOND
            / u128::from(PIT_INPUT_FREQUENCY_HZ);
    (elapsed_nanoseconds / NANOS_PER_MILLISECOND).min(u128::from(u64::MAX)) as u64
}

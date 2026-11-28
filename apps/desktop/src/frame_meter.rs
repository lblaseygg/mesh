//! Frame-time samples for the transcript spike.
//!
//! The view records one sample each time it renders. The numbers are what
//! Luis reads on the overlay and in stderr. This module does not know about
//! GPUI, so the math can be tested without a window.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// 60fps frame budget, in milliseconds.
pub(crate) const FRAME_BUDGET_MS: f64 = 1000.0 / 60.0;

/// How many recent frames the overlay summarizes.
const SAMPLE_WINDOW: usize = 120;

/// How often a stderr summary is due, measured from the first sample in the period.
const SUMMARY_EVERY: Duration = Duration::from_secs(2);

/// Rolling frame times for the debug overlay.
#[derive(Debug)]
pub(crate) struct FrameMeter {
    last_render: Option<Instant>,
    last_summary: Option<Instant>,
    samples_ms: VecDeque<f64>,
    /// Samples since the last stderr summary. Cleared when that summary is taken.
    period_samples: Vec<f64>,
    last_stats: Option<FrameStats>,
}

/// One overlay snapshot after a rendered frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameStats {
    pub(crate) last_ms: f64,
    pub(crate) mean_ms: f64,
    pub(crate) p95_ms: f64,
    pub(crate) max_ms: f64,
    pub(crate) fps: f64,
    pub(crate) samples: usize,
    pub(crate) over_budget: u32,
}

/// Stderr summary for a two-second stretch of renders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameSummary {
    pub(crate) mean_ms: f64,
    pub(crate) p95_ms: f64,
    pub(crate) max_ms: f64,
    pub(crate) fps: f64,
    pub(crate) over_budget: u32,
    pub(crate) frames: u32,
}

impl FrameMeter {
    pub(crate) fn new() -> Self {
        Self {
            last_render: None,
            last_summary: None,
            samples_ms: VecDeque::with_capacity(SAMPLE_WINDOW),
            period_samples: Vec::new(),
            last_stats: None,
        }
    }

    pub(crate) fn last_stats(&self) -> Option<FrameStats> {
        self.last_stats
    }

    /// Record a render at `now`. The first call only starts the clock.
    pub(crate) fn record(&mut self, now: Instant) -> Option<FrameStats> {
        let Some(previous) = self.last_render else {
            self.last_render = Some(now);
            self.last_summary = Some(now);
            return None;
        };
        self.last_render = Some(now);
        let dt_ms = now.saturating_duration_since(previous).as_secs_f64() * 1000.0;
        if self.samples_ms.len() == SAMPLE_WINDOW {
            self.samples_ms.pop_front();
        }
        self.samples_ms.push_back(dt_ms);
        self.period_samples.push(dt_ms);
        let stats = stats_from_samples(self.samples_ms.iter().copied(), dt_ms);
        self.last_stats = Some(stats);
        Some(stats)
    }

    /// A summary when at least [`SUMMARY_EVERY`] has passed since the period started.
    pub(crate) fn take_summary(&mut self, now: Instant) -> Option<FrameSummary> {
        let started = self.last_summary?;
        if now.saturating_duration_since(started) < SUMMARY_EVERY || self.period_samples.is_empty()
        {
            return None;
        }
        let last_ms = self.period_samples.last().copied().unwrap_or(0.0);
        let stats = stats_from_samples(self.period_samples.iter().copied(), last_ms);
        let summary = FrameSummary {
            mean_ms: stats.mean_ms,
            p95_ms: stats.p95_ms,
            max_ms: stats.max_ms,
            fps: stats.fps,
            over_budget: stats.over_budget,
            frames: u32::try_from(stats.samples).unwrap_or(u32::MAX),
        };
        self.period_samples.clear();
        self.last_summary = Some(now);
        Some(summary)
    }
}

impl Default for FrameMeter {
    fn default() -> Self {
        Self::new()
    }
}

fn stats_from_samples(samples: impl IntoIterator<Item = f64>, last_ms: f64) -> FrameStats {
    let mut ordered: Vec<f64> = samples.into_iter().collect();
    ordered.sort_by(f64::total_cmp);
    let sum: f64 = ordered.iter().sum();
    let mean_ms = sum / (ordered.len() as f64);
    let max_ms = ordered.last().copied().unwrap_or(last_ms);
    let over_budget = ordered
        .iter()
        .filter(|sample| **sample > FRAME_BUDGET_MS)
        .count() as u32;
    FrameStats {
        last_ms,
        mean_ms,
        p95_ms: percentile(&ordered, 0.95),
        max_ms,
        fps: if mean_ms > 0.0 { 1000.0 / mean_ms } else { 0.0 },
        samples: ordered.len(),
        over_budget,
    }
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (sorted.len() as f64 * fraction).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

#[cfg(test)]
mod tests {
    use super::{FrameMeter, FRAME_BUDGET_MS};
    use std::time::{Duration, Instant};

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn first_record_does_not_emit_a_sample() {
        let start = Instant::now();
        let mut meter = FrameMeter::new();
        assert!(meter.record(start).is_none());
        assert!(meter.last_stats().is_none());
        assert!(meter.take_summary(at(start, 2_000)).is_none());
    }

    #[test]
    fn record_computes_last_mean_p95_and_budget() {
        let start = Instant::now();
        let mut meter = FrameMeter::new();
        meter.record(start);
        // Intervals: 10, 20, 30, 40, 50 ms. Only 10 ms is inside the 16.7 ms budget.
        let mut last = None;
        for millis in [10, 30, 60, 100, 150] {
            last = meter.record(at(start, millis));
        }
        let stats = last.unwrap();
        assert!((stats.last_ms - 50.0).abs() < 0.001);
        assert!((stats.mean_ms - 30.0).abs() < 0.001);
        assert!((stats.max_ms - 50.0).abs() < 0.001);
        // n = 5, ceil(0.95 * 5) = 5, nearest rank index 4 → 50
        assert!((stats.p95_ms - 50.0).abs() < 0.001);
        assert!((stats.fps - (1000.0 / 30.0)).abs() < 0.001);
        assert_eq!(stats.samples, 5);
        assert_eq!(stats.over_budget, 4);
        assert!(stats.last_ms > FRAME_BUDGET_MS);
    }

    #[test]
    fn under_budget_interval_is_not_counted_over() {
        let start = Instant::now();
        let mut meter = FrameMeter::new();
        meter.record(start);
        let stats = meter.record(at(start, 10)).unwrap();
        assert!((stats.last_ms - 10.0).abs() < 0.001);
        assert_eq!(stats.over_budget, 0);
        assert!(stats.last_ms < FRAME_BUDGET_MS);
    }

    #[test]
    fn summary_waits_two_seconds_then_resets_the_period() {
        let start = Instant::now();
        let mut meter = FrameMeter::new();
        meter.record(start);
        meter.record(at(start, 30));
        assert!(meter.take_summary(at(start, 1_999)).is_none());
        let summary = meter.take_summary(at(start, 2_000)).unwrap();
        assert_eq!(summary.frames, 1);
        assert_eq!(summary.over_budget, 1);
        assert!((summary.max_ms - 30.0).abs() < 0.001);
        assert!(meter.take_summary(at(start, 3_000)).is_none());
        meter.record(at(start, 40));
        let next = meter.take_summary(at(start, 4_000)).unwrap();
        assert_eq!(next.frames, 1);
        assert_eq!(next.over_budget, 0);
        assert!((next.max_ms - 10.0).abs() < 0.001);
    }

    #[test]
    fn sample_window_drops_the_oldest_frame() {
        let start = Instant::now();
        let mut meter = FrameMeter::new();
        meter.record(start);
        let mut cursor = 0;
        // 121 intervals: the first is 50 ms, the rest are 10 ms.
        cursor += 50;
        meter.record(at(start, cursor));
        for _ in 0..120 {
            cursor += 10;
            meter.record(at(start, cursor));
        }
        let stats = meter.last_stats().unwrap();
        assert_eq!(stats.samples, 120);
        assert!((stats.last_ms - 10.0).abs() < 0.001);
        assert!((stats.max_ms - 10.0).abs() < 0.001);
        assert_eq!(stats.over_budget, 0);
    }
}

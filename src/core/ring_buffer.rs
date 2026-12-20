use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Fixed capacity for every telemetry time series in KubeSpark.
pub const RING_CAPACITY: usize = 60;

/// A bounded ring buffer of timestamped samples. Older samples are dropped
/// once the buffer reaches its fixed capacity.
#[derive(Clone, Debug)]
pub struct TimeSeriesRingBuffer {
    capacity: usize,
    samples: VecDeque<(Instant, f64)>,
}

impl Default for TimeSeriesRingBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TimeSeriesRingBuffer {
    pub fn new() -> Self {
        Self::with_capacity(RING_CAPACITY)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            samples: VecDeque::with_capacity(capacity),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn push(&mut self, at: Instant, value: f64) {
        if !value.is_finite() {
            return;
        }
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back((at, value));
    }

    pub fn latest(&self) -> Option<(Instant, f64)> {
        self.samples.back().copied()
    }

    pub fn latest_value(&self) -> Option<f64> {
        self.samples.back().map(|(_, value)| *value)
    }

    pub fn latest_age(&self, now: Instant) -> Option<Duration> {
        self.latest()
            .map(|(at, _)| now.saturating_duration_since(at))
    }

    /// True when a valid sample exists but is older than max_age.
    pub fn is_stale(&self, now: Instant, max_age: Duration) -> bool {
        self.latest_age(now).is_some_and(|age| age > max_age)
    }

    pub fn values(&self) -> Vec<f64> {
        self.samples.iter().map(|(_, value)| *value).collect()
    }

    pub fn samples(&self) -> impl Iterator<Item = (Instant, f64)> + '_ {
        self.samples.iter().copied()
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

/// Compute a Prometheus counter rate between two samples.
///
/// * Non-monotonic timestamps return None.
/// * A decrease in the counter (pod restart) is treated as a reset with
///   delta = v1 so the new counter is measured from zero.
/// * Non-finite values are ignored.
pub fn counter_rate(t0: Instant, v0: f64, t1: Instant, v1: f64) -> Option<f64> {
    if t1 <= t0 || !v0.is_finite() || !v1.is_finite() || v0 < 0.0 || v1 < 0.0 {
        return None;
    }
    let elapsed = t1.duration_since(t0).as_secs_f64();
    if elapsed <= 0.0 {
        return None;
    }
    let delta = if v1 < v0 { v1 } else { v1 - v0 };
    Some(delta / elapsed)
}

/// Tracks the previous observation of a monotonically increasing counter.
#[derive(Clone, Debug, Default)]
pub struct CounterRateTracker {
    previous: Option<(Instant, f64)>,
}

impl CounterRateTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe a new counter value and return its per-second rate since the
    /// previous observation (if one exists).
    pub fn observe(&mut self, at: Instant, value: f64) -> Option<f64> {
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        let rate = self
            .previous
            .and_then(|(t0, v0)| counter_rate(t0, v0, at, value));
        self.previous = Some((at, value));
        rate
    }

    pub fn reset(&mut self) {
        self.previous = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ring_buffer_keeps_newest_capacity_samples() {
        let start = Instant::now();
        let mut buffer = TimeSeriesRingBuffer::with_capacity(3);
        for value in 0..5 {
            buffer.push(start + Duration::from_secs(value), value as f64);
        }
        assert_eq!(buffer.len(), 3);
        assert_eq!(buffer.values(), vec![2.0, 3.0, 4.0]);
        assert_eq!(buffer.latest_value(), Some(4.0));
    }

    #[test]
    fn default_ring_buffer_capacity_is_sixty() {
        let buffer = TimeSeriesRingBuffer::new();
        assert_eq!(buffer.capacity(), RING_CAPACITY);
        assert_eq!(RING_CAPACITY, 60);
    }

    #[test]
    fn counter_rates_and_resets() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(10);
        assert_eq!(counter_rate(t0, 100.0, t1, 140.0), Some(4.0));
        assert_eq!(counter_rate(t0, 140.0, t1, 20.0), Some(2.0));
        assert_eq!(counter_rate(t1, 10.0, t0, 20.0), None);
        assert_eq!(counter_rate(t0, f64::NAN, t1, 20.0), None);
        assert_eq!(counter_rate(t0, f64::INFINITY, t1, 20.0), None);
    }

    #[test]
    fn tracker_emits_rate_after_baseline() {
        let t0 = Instant::now();
        let mut tracker = CounterRateTracker::new();
        assert_eq!(tracker.observe(t0, 100.0), None);
        assert_eq!(
            tracker.observe(t0 + Duration::from_secs(5), 125.0),
            Some(5.0)
        );
        assert_eq!(
            tracker.observe(t0 + Duration::from_secs(10), 5.0),
            Some(1.0)
        );
    }

    #[test]
    fn staleness_reports_old_latest_sample() {
        let t0 = Instant::now();
        let mut buffer = TimeSeriesRingBuffer::new();
        buffer.push(t0, 1.0);
        assert!(!buffer.is_stale(t0 + Duration::from_secs(29), Duration::from_secs(30)));
        assert!(buffer.is_stale(t0 + Duration::from_secs(31), Duration::from_secs(30)));
    }
}

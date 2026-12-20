use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const DEFAULT_IDLE_THRESHOLD_PCT: f32 = 5.0;
pub const DEFAULT_IDLE_DURATION: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WasteConfig {
    pub idle_threshold_pct: f32,
    pub idle_duration: Duration,
}

impl Default for WasteConfig {
    fn default() -> Self {
        Self {
            idle_threshold_pct: DEFAULT_IDLE_THRESHOLD_PCT,
            idle_duration: DEFAULT_IDLE_DURATION,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GpuPodSample {
    pub namespace: String,
    pub pod: String,
    pub gpu_count: u64,
    pub max_util_pct: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IdleGpuPod {
    pub namespace: String,
    pub pod: String,
    pub gpu_count: u64,
    pub max_util_pct: Option<f32>,
    pub idle_duration: Duration,
}

#[derive(Clone, Debug, Default)]
struct IdleState {
    low_util_since: Option<Instant>,
}

/// State machine that marks GPU pods idle after sustained low utilization.
#[derive(Clone, Debug, Default)]
pub struct IdleGpuDetector {
    config: WasteConfig,
    states: HashMap<(String, String), IdleState>,
}

impl IdleGpuDetector {
    pub fn new(config: WasteConfig) -> Self {
        Self {
            config,
            states: HashMap::new(),
        }
    }

    pub fn config(&self) -> WasteConfig {
        self.config
    }

    pub fn set_config(&mut self, config: WasteConfig) {
        self.config = config;
    }

    pub fn clear(&mut self) {
        self.states.clear();
    }

    /// Observe the latest scrape for GPU-requesting pods and return all pods
    /// currently considered idle.
    pub fn observe(&mut self, samples: &[GpuPodSample], now: Instant) -> Vec<IdleGpuPod> {
        let mut seen = Vec::new();
        for sample in samples {
            if sample.gpu_count == 0 {
                continue;
            }
            let key = (sample.namespace.clone(), sample.pod.clone());
            seen.push(key.clone());
            let state = self.states.entry(key).or_default();
            match sample.max_util_pct {
                Some(util) if util < self.config.idle_threshold_pct => {
                    if state.low_util_since.is_none() {
                        state.low_util_since = Some(now);
                    }
                }
                _ => {
                    state.low_util_since = None;
                }
            }
        }
        // Drop stale pods no longer requesting GPUs.
        self.states.retain(|key, _| seen.contains(key));

        let mut idle: Vec<IdleGpuPod> = samples
            .iter()
            .filter(|sample| sample.gpu_count > 0)
            .filter_map(|sample| {
                let key = (sample.namespace.clone(), sample.pod.clone());
                let since = self.states.get(&key)?.low_util_since?;
                let duration = now.saturating_duration_since(since);
                (duration >= self.config.idle_duration).then(|| IdleGpuPod {
                    namespace: sample.namespace.clone(),
                    pod: sample.pod.clone(),
                    gpu_count: sample.gpu_count,
                    max_util_pct: sample.max_util_pct,
                    idle_duration: duration,
                })
            })
            .collect();
        idle.sort_by(|a, b| {
            b.idle_duration
                .cmp(&a.idle_duration)
                .then_with(|| a.namespace.cmp(&b.namespace))
                .then_with(|| a.pod.cmp(&b.pod))
        });
        idle
    }

    /// Detailed state for a pod, primarily for tests and diagnostics.
    pub fn low_util_since(&self, namespace: &str, pod: &str) -> Option<Instant> {
        self.states
            .get(&(namespace.to_string(), pod.to_string()))
            .and_then(|state| state.low_util_since)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(util: Option<f32>) -> GpuPodSample {
        GpuPodSample {
            namespace: "ml".into(),
            pod: "trainer-0".into(),
            gpu_count: 2,
            max_util_pct: util,
        }
    }

    #[test]
    fn idle_threshold_requires_fifteen_minutes() {
        let mut detector = IdleGpuDetector::new(WasteConfig::default());
        let start = Instant::now();
        assert!(detector.observe(&[sample(Some(2.0))], start).is_empty());
        assert!(detector
            .observe(
                &[sample(Some(3.0))],
                start + Duration::from_secs(14 * 60 + 59)
            )
            .is_empty());
        let flagged = detector.observe(
            &[sample(Some(1.0))],
            start + Duration::from_secs(15 * 60 + 1),
        );
        assert_eq!(flagged.len(), 1);
        assert_eq!(flagged[0].pod, "trainer-0");
        assert_eq!(flagged[0].gpu_count, 2);
        assert_eq!(flagged[0].idle_duration, Duration::from_secs(15 * 60 + 1));
    }

    #[test]
    fn spike_above_threshold_resets_timer() {
        let mut detector = IdleGpuDetector::new(WasteConfig::default());
        let start = Instant::now();
        detector.observe(&[sample(Some(1.0))], start);
        detector.observe(&[sample(Some(10.0))], start + Duration::from_secs(10 * 60));
        assert_eq!(detector.low_util_since("ml", "trainer-0"), None);
        assert!(detector
            .observe(&[sample(Some(1.0))], start + Duration::from_secs(20 * 60))
            .is_empty());
        assert!(detector
            .observe(
                &[sample(Some(1.0))],
                start + Duration::from_secs(34 * 60 + 59)
            )
            .is_empty());
        assert_eq!(
            detector
                .observe(
                    &[sample(Some(1.0))],
                    start + Duration::from_secs(35 * 60 + 1)
                )
                .len(),
            1
        );
    }

    #[test]
    fn cpu_pods_and_missing_metrics_are_ignored() {
        let mut detector = IdleGpuDetector::new(WasteConfig::default());
        let start = Instant::now();
        let cpu = GpuPodSample {
            namespace: "ml".into(),
            pod: "cpu".into(),
            gpu_count: 0,
            max_util_pct: Some(0.0),
        };
        let missing = GpuPodSample {
            namespace: "ml".into(),
            pod: "no-dcgm".into(),
            gpu_count: 1,
            max_util_pct: None,
        };
        assert!(detector.observe(&[cpu, missing], start).is_empty());
        assert!(detector
            .observe(
                &[GpuPodSample {
                    namespace: "ml".into(),
                    pod: "no-dcgm".into(),
                    gpu_count: 1,
                    max_util_pct: None,
                }],
                start + Duration::from_secs(20 * 60)
            )
            .is_empty());
    }
}

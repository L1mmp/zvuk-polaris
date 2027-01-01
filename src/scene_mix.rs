use crate::artwork::NAMES;
use rand::seq::SliceRandom;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Change {
    #[default]
    Track,
    Timer,
    Cycle,
}

fn default_speed() -> f64 {
    1.
}
fn default_seconds() -> u64 {
    10
}
fn default_transition() -> f32 {
    1.2
}

// Period of the principal motion in each procedural scene. Secondary layers
// such as sparks, starlight and the planet's rings have independent periods.
pub fn cycle(scene: u8) -> f64 {
    use std::f64::consts::TAU;
    match scene {
        1 => 19.,
        2 => TAU / 0.62,
        3 => TAU / 0.49,
        4 => 350. / 19.,
        5 => TAU / 0.065,
        6 => TAU / 1.65,
        7 => TAU / 2.35,
        8 => 1. / 0.21,
        9 => 1. / 0.24,
        10 | 12 => TAU / 0.49,
        11 | 16 => TAU / 0.37,
        13 => TAU / 0.31,
        14 => TAU / 0.43,
        15 => TAU / 0.138,
        17 => TAU / 0.28,
        18 => 6144. / 94.,
        19 => TAU / 2.74,
        20 => 8.,
        _ => unreachable!(),
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Mix {
    pub enabled: bool,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(skip)]
    pub animation_time: f64,
    #[serde(skip)]
    custom_cycles: std::collections::BTreeMap<u8, f64>,
    pub selected: Vec<u8>,
    pub current: u8,
    pub change: Change,
    #[serde(default = "default_seconds")]
    pub seconds: u64,
    #[serde(default = "default_transition")]
    pub transition: f32,
    pub ordered: bool,
    #[serde(skip)]
    pub demo: bool,
    #[serde(skip)]
    delay: f64,
    #[serde(skip)]
    upcoming: Option<Vec<u8>>,
    #[serde(skip)]
    track: Option<u64>,
    #[serde(skip)]
    elapsed: Duration,
    #[serde(skip)]
    last: Option<Instant>,
}

impl Mix {
    pub fn from_prefs(v: &serde_json::Value, fallback: u8) -> Self {
        let mut mix: Self = serde_json::from_value(v.clone()).unwrap_or_default();
        mix.selected
            .retain(|n| (1..NAMES.len() as u8).contains(n) || *n >= crate::custom::FIRST);
        if mix.selected.is_empty() {
            mix.selected = vec![fallback, 1, 6, 8, 10, 18];
            mix.current = fallback;
        }
        let mut seen = std::collections::HashSet::new();
        mix.selected.retain(|n| seen.insert(*n));
        if !mix.selected.contains(&mix.current) {
            mix.current = mix.selected[0]
        }
        mix.speed = if mix.speed > 0. {
            (mix.speed * 10.).round().clamp(1., 10.) / 10.
        } else {
            default_speed()
        };
        mix.seconds = mix.seconds.clamp(3, 120);
        mix.transition = mix.transition.clamp(0., 2.5);
        if v.is_null() {
            mix.transition = default_transition();
            mix.seconds = default_seconds();
        }
        mix
    }
    pub fn set_custom_cycles(&mut self, cycles: std::collections::BTreeMap<u8, f64>) {
        self.custom_cycles = cycles;
        self.upcoming = None;
    }
    pub fn period(&self) -> f64 {
        if self.current >= crate::custom::FIRST {
            self.custom_cycles
                .get(&self.current)
                .copied()
                .unwrap_or(f64::INFINITY)
        } else {
            cycle(self.current)
        }
    }
    fn timer_time(&self) -> f64 {
        (self.elapsed.as_secs_f64() - self.delay).max(0.)
    }
    fn fraction(&self) -> f64 {
        match self.change {
            Change::Track => 0.,
            Change::Timer => self.timer_time() / self.seconds as f64,
            Change::Cycle => self.animation_time / self.period(),
        }
    }
    pub fn progress(&self) -> f32 {
        self.fraction().min(1.) as f32
    }
    pub fn select(&mut self, scene: u8) {
        if let Some(i) = self.selected.iter().position(|&n| n == scene) {
            if self.selected.len() == 1 {
                return;
            }
            self.selected.remove(i);
            if self.current == scene {
                self.current = self.selected[0]
            }
        } else {
            self.selected.push(scene);
            self.current = scene;
        }
        self.restart();
    }
    pub fn restart(&mut self) {
        self.upcoming = None;
        self.delay = 0.;
        self.elapsed = Duration::ZERO;
        self.animation_time = 0.;
        self.last = None;
    }
    pub fn next(&mut self) {
        if self.selected.len() < 2 {
            return;
        }
        self.delay = self.transition as f64;
        self.elapsed = Duration::ZERO;
        self.animation_time = 0.;
        if self.ordered {
            let i = self
                .selected
                .iter()
                .position(|id| *id == self.current)
                .unwrap_or_default();
            self.current = self.selected[(i + 1) % self.selected.len()];
            return;
        }
        let initial = self.upcoming.is_none();
        let upcoming = self.upcoming.get_or_insert_default();
        if upcoming.is_empty() {
            upcoming.clone_from(&self.selected);
            upcoming.shuffle(&mut rand::rng());
            if initial {
                // Count the already visible scene in the first round.
                upcoming.retain(|n| *n != self.current);
            } else if upcoming.last() == Some(&self.current) {
                let last = upcoming.len() - 1;
                upcoming.swap(0, last);
            }
        }
        self.current = upcoming.pop().unwrap();
    }
    pub fn started(&mut self, entry: u64) {
        self.last = None;
        if self.enabled && self.change == Change::Track && self.track.is_some_and(|id| id != entry)
        {
            self.next();
        }
        self.track = Some(entry);
    }
    pub fn playback(&mut self, now: Instant, active: bool) {
        if !active || !self.enabled {
            self.last = None;
            return;
        }
        if let Some(last) = self.last.replace(now) {
            // Integrate only the new interval so changing speed cannot seek the scene.
            let before = self.timer_time();
            self.elapsed += now.saturating_duration_since(last);
            self.animation_time += (self.timer_time() - before) * self.speed;
            if self.selected.len() > 1 && self.fraction() >= 1. - 1e-10 {
                self.next()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn track_mode_and_restore() {
        let mut m = Mix::from_prefs(
            &json!({"enabled":true,"selected":[0,3,3,7,10,NAMES.len()],"current":3}),
            1,
        );
        assert_eq!(m.selected, [3, 7, 10]);
        let mut seen = vec![];
        for id in 0..3 {
            m.started(id);
            seen.push(m.current);
            m.started(id);
            assert_eq!(seen.last(), Some(&m.current));
        }
        seen.sort();
        assert_eq!(seen, m.selected);
        let last = m.current;
        m.next();
        assert_ne!(last, m.current);
        let saved = serde_json::to_value(&m).unwrap();
        let restored = Mix::from_prefs(&saved, 1);
        assert_eq!(restored.current, m.current);
        assert_eq!(restored.selected, m.selected);
        assert!(restored.enabled);
    }
    #[test]
    fn ordered_cycles_and_transitions() {
        let mut m = Mix::from_prefs(
            &json!({"enabled":true,"ordered":true,"selected":[1,10,19],"change":"Cycle","transition":1.5}),
            1,
        );
        let t = Instant::now();
        m.playback(t, true);
        m.playback(t + Duration::from_secs(19), true);
        assert_eq!(m.current, 10);
        m.playback(t + Duration::from_secs(33), true);
        assert_eq!(m.current, 10);
        m.playback(t + Duration::from_secs(34), true);
        assert_eq!(m.current, 19);
        for id in 1..NAMES.len() as u8 {
            assert!(cycle(id) > 0.)
        }
    }
    #[test]
    fn speed_is_persistent_and_only_scales_animation() {
        let t = Instant::now();
        let mut m = Mix::from_prefs(
            &json!({"enabled":true,"selected":[20,2],"change":"Cycle","transition":1.5,"ordered":true}),
            20,
        );
        assert_eq!(m.speed, 1.);
        m.playback(t, true);
        m.playback(t + Duration::from_secs(3), true);
        m.speed = 0.1;
        m.playback(t + Duration::from_secs(52), true);
        assert_eq!(m.current, 20);
        assert!((m.animation_time - 7.9).abs() < 1e-8);
        m.playback(t + Duration::from_secs(53), true);
        assert_eq!(m.current, 2);
        m.playback(t + Duration::from_secs(55), true);
        assert!((m.animation_time - 0.05).abs() < 1e-8);
        let saved = serde_json::to_value(&m).unwrap();
        assert_eq!(Mix::from_prefs(&saved, 1).speed, 0.1);
        assert_eq!(Mix::from_prefs(&saved, 1).animation_time, 0.);
    }
    #[test]
    fn timer_counts_only_playing_time() {
        let mut m = Mix::from_prefs(
            &json!({"enabled":true,"selected":[1,2],"change":"Timer","seconds":15,"speed":0.1}),
            1,
        );
        let t = Instant::now();
        m.playback(t, true);
        m.playback(t + Duration::from_secs(8), true);
        m.playback(t + Duration::from_secs(8), false);
        m.playback(t + Duration::from_secs(88), true);
        assert_eq!(m.current, 1);
        m.playback(t + Duration::from_secs(96), true);
        assert_eq!(m.current, 2);
        m.select(2);
        m.select(1);
        assert_eq!(m.selected, [1]);
        assert_eq!(m.current, 1);
    }
}

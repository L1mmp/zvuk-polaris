#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Random,
    NoRepeats,
}

impl Mode {
    pub const ALL: [Self; 2] = [Self::Random, Self::NoRepeats];

    pub fn name(self) -> &'static str {
        match self {
            Self::Random => "Случайный",
            Self::NoRepeats => "Без повторов",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Random => "Любой трек, кроме текущего.",
            Self::NoRepeats => "Каждый трек один раз за круг.",
        }
    }
}

#[derive(Default)]
pub struct Order {
    mode: Mode,
    len: usize,
    last: Option<usize>,
    remaining: Vec<usize>,
}

impl Order {
    pub fn from_prefs(value: &serde_json::Value) -> Self {
        Self {
            mode: serde_json::from_value(value.clone()).unwrap_or_default(),
            ..Self::default()
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) -> bool {
        if self.mode == mode {
            return false;
        }
        self.mode = mode;
        self.reset();
        true
    }

    pub fn reset(&mut self) {
        self.len = 0;
        self.last = None;
        self.remaining.clear();
    }

    pub fn pick(&mut self, current: usize, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        if self.mode == Mode::Random {
            return (current + rand::random_range(1..len)) % len;
        }
        if self.len != len {
            self.reset();
            self.len = len;
            self.remaining.extend(0..len);
        }
        // A manual selection also counts as heard. Normal skips are O(1).
        if self.last != Some(current)
            && let Some(i) = self.remaining.iter().position(|&i| i == current)
        {
            self.remaining.swap_remove(i);
        }
        let index = if self.remaining.is_empty() {
            // Start a full new cycle, excluding the previous song only on the first draw.
            self.remaining.extend(0..len);
            (current + rand::random_range(1..len)) % len
        } else {
            rand::random_range(0..self.remaining.len())
        };
        let next = self.remaining.swap_remove(index);
        self.last = Some(next);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_is_the_default_and_skips_current() {
        for value in [serde_json::Value::Null, serde_json::json!("unknown")] {
            let mut order = Order::from_prefs(&value);
            assert_eq!(order.mode(), Mode::Random);
            assert_eq!(order.pick(0, 1), 0);
            assert_eq!(order.pick(0, 2), 1);
            assert_eq!(order.pick(1, 2), 0);
        }
    }

    #[test]
    fn each_round_includes_the_entire_library_and_avoids_boundary_repeats() {
        let mut order = Order::default();
        order.set_mode(Mode::NoRepeats);
        let mut order = Order::from_prefs(&serde_json::json!(order.mode()));
        assert_eq!(order.mode(), Mode::NoRepeats);
        for len in [2, 51, 257] {
            let mut current = len - 1;
            for round in 0..4 {
                let mut played = vec![false; len];
                if round == 0 {
                    played[current] = true;
                }
                for _ in usize::from(round == 0)..len {
                    let next = order.pick(current, len);
                    assert_ne!(next, current);
                    assert!(!played[next]);
                    played[next] = true;
                    current = next;
                }
                assert!(played.into_iter().all(|heard| heard));
            }
        }
    }

    #[test]
    fn a_manual_jump_counts_and_replacing_the_queue_starts_over() {
        let mut order = Order::default();
        order.set_mode(Mode::NoRepeats);
        let first = order.pick(0, 4);
        let manual = if first == 1 { 2 } else { 1 };
        let next = order.pick(manual, 4);
        assert!(![0, first, manual].contains(&next));
        order.reset();
        assert_ne!(order.pick(3, 4), 3);
        assert_eq!(order.remaining.len(), 2);
    }
}

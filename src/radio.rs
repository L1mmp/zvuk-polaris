use super::*;
#[derive(Default)]
pub struct State {
    pub draft: wave::Options,
    pub active: Option<wave::Options>,
    pub loading: bool,
    pub serial: u64,
    pub advance: bool,
    pub filters: bool,
    pub failed: Option<bool>,
}
impl State {
    pub fn from_prefs(v: &serde_json::Value) -> Self {
        let mut draft: wave::Options =
            serde_json::from_value(v["wave"].clone()).unwrap_or_default();
        draft.genres.retain(|i| *i < wave::GENRES.len());
        draft.popular = draft.popular.min(2);
        draft.language = draft.language.min(3);
        draft.energy = draft.energy.clamp(0., 1.);
        draft.fun = draft.fun.clamp(0., 1.);
        draft.preset = draft.preset.filter(|v| *v < 8);
        Self {
            draft,
            ..Default::default()
        }
    }
    pub fn stop(&mut self) {
        self.active = None;
        self.loading = false;
        self.advance = false;
        self.failed = None;
        self.serial += 1;
    }
}
fn fresh_tracks(list: &mut Vec<Item>, queue: &[Item]) {
    let mut seen: HashSet<_> = queue.iter().rev().take(40).map(|t| t.id.clone()).collect();
    list.retain(|t| !t.id.is_empty() && seen.insert(t.id.clone()));
    library::identify(list);
}
impl App {
    pub fn request_wave(&mut self, fresh: bool) {
        if self.guest() {
            self.error = LOGIN_LISTEN.into();
            return;
        }
        if self.radio.loading && !fresh {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let options = if fresh {
            self.save_settings();
            self.radio.draft.clone()
        } else if let Some(opts) = &self.radio.active {
            opts.clone()
        } else {
            return;
        };
        self.radio.loading = true;
        self.radio.failed = None;
        self.radio.serial += 1;
        let n = self.radio.serial;
        self.error.clear();
        self.bus.work(move || {
            let result = wave::load(&api, &options);
            Msg::Wave(n, fresh, options, result)
        })
    }
    pub fn wave_results(
        &mut self,
        fresh: bool,
        options: wave::Options,
        result: api::Result<Vec<Item>>,
    ) {
        self.radio.loading = false;
        let tracks = result.and_then(|mut items| {
            fresh_tracks(&mut items, if fresh { &[] } else { &self.queue });
            if items.is_empty() {
                Err("В потоке нет новых треков. Измените настройки или повторите.".into())
            } else {
                Ok(items)
            }
        });
        let items = match tracks {
            Ok(list) => list,
            Err(e) => {
                self.radio.failed = Some(fresh);
                self.error = e;
                return;
            }
        };
        let at = if fresh { 0 } else { self.queue.len() };
        if fresh {
            self.order.reset();
            self.panes.resolving.clear();
            self.queue.clear();
            self.panes.playing = None;
            self.panes.previous.clear();
            self.panes.next.clear();
            self.radio.active = Some(options);
        }
        self.queue.extend(items);
        if self.page == Page::Queue {
            self.batch.list = self.queue.clone()
        }
        if fresh || self.radio.advance {
            self.play(at)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn append_filters_recent_repeats() {
        let track = |id: &str| Item {
            id: id.into(),
            ..Default::default()
        };
        let mut next = vec![track("2"), track("1"), track("2"), track("3")];
        fresh_tracks(&mut next, &[track("1")]);
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].id, "2");
        assert_ne!(next[0].entry, next[1].entry);
    }
}

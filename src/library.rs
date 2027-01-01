use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

fn unique() -> u64 {
    static ID: AtomicU64 = AtomicU64::new(1);
    ID.fetch_add(1, Relaxed)
}
pub fn identify(items: &mut [Item]) {
    for item in items {
        item.entry = unique()
    }
}
#[derive(Default)]
pub struct Panes {
    pub lists: BTreeMap<String, Vec<Item>>,
    pub patterns: BTreeMap<String, u32>,
    pub mode: u8,
    pub detail: u8,
    pub animation: u8,
    pub scene: u8,
    pub last_scene: u8,
    pub mix: scene_mix::Mix,
    pub tune: bool,
    pub keyboard_focus: bool,
    pub orbit_motion: u8,
    pub spectrum: bool,
    pub focus: usize,
    pub playing: Option<u64>,
    pub full: bool,
    pub hidden: bool,
    pub find: bool,
    pub filter: String,
    pub previous: Vec<u64>,
    pub next: Vec<u64>,
    pub resolving: HashSet<u64>,
    pub edit: Option<(String, String, bool)>,
    pub no_seek: bool,
    pub seek: Option<(u64, f32)>,
    pub device_error: bool,
    pub resume: f32,
    pub scroll: bool,
    pub sort: bool,
}
impl Panes {
    pub fn new(v: &serde_json::Value) -> Self {
        let registered = custom::Catalog::from_settings(v);
        let id = |n: u64| {
            u8::try_from(n).ok().filter(|n| {
                (*n as usize) < artwork::NAMES.len()
                    || (*n >= custom::FIRST && registered.ids.values().any(|id| id == n))
            })
        };
        let scene = id(v["scene"]
            .as_u64()
            .unwrap_or(u64::from(v["planet"] == true)))
        .unwrap_or(1);
        let last_scene = if scene > 0 {
            scene
        } else {
            id(v["last_scene"].as_u64().unwrap_or(1))
                .unwrap_or(1)
                .max(1)
        };
        let mut mix = scene_mix::Mix::from_prefs(&v["scene_mix"], last_scene);
        mix.selected.retain(|n| id(*n as u64).is_some());
        if mix.selected.is_empty() {
            mix.selected.push(last_scene);
        }
        if !mix.selected.contains(&mix.current) {
            mix.current = mix.selected[0];
        }
        Self {
            lists: serde_json::from_value(v["lists"].clone()).unwrap_or_default(),
            patterns: serde_json::from_value(v["patterns"].clone()).unwrap_or_default(),
            detail: v["detail"].as_u64().unwrap_or(2).min(4) as u8,
            scene,
            last_scene,
            mix,
            orbit_motion: match v["orbit_motion"].as_u64() {
                Some(0) => 0,
                Some(3) => 3,
                _ => 1,
            },
            animation: v["animation"].as_u64().unwrap_or(1).min(3) as u8,
            mode: v["mode"].as_u64().unwrap_or(1).min(2) as u8,
            spectrum: v["spectrum"] != false,
            ..Default::default()
        }
    }
}
pub fn pick_files() -> Msg {
    use lofty::{
        file::{AudioFile, TaggedFileExt},
        tag::Accessor,
    };
    let files = rfd::FileDialog::new()
        .add_filter("Аудио", &["mp3", "ogg", "flac", "m4a", "wav"])
        .pick_files()
        .unwrap_or_default();
    Msg::Files(
        files
            .into_iter()
            .map(|path| {
                let meta = lofty::read_from_path(&path).ok();
                let tag = meta
                    .as_ref()
                    .and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
                let title = tag
                    .and_then(|t| t.title())
                    .map(|s| s.into_owned())
                    .unwrap_or_else(|| {
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string()
                    });
                let id = format!("local:{}", path.display());
                Item {
                    title,
                    artist: tag
                        .and_then(|t| t.artist())
                        .map(|s| s.into_owned())
                        .unwrap_or_else(|| "На компьютере".into()),
                    album: tag
                        .and_then(|t| t.album())
                        .map(|s| s.into_owned())
                        .unwrap_or_default(),
                    duration: meta
                        .as_ref()
                        .map(|m| m.properties().duration().as_secs())
                        .unwrap_or(0),
                    cover: id.clone(),
                    id,
                    file: Some(path),
                    ..Default::default()
                }
            })
            .collect(),
    )
}
pub fn visible(list: &[Item], filter: &str, sort: bool) -> Vec<usize> {
    let needle = filter.to_lowercase();
    let mut ids: Vec<_> = list
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            needle.is_empty()
                || t.title.to_lowercase().contains(&needle)
                || t.artist.to_lowercase().contains(&needle)
        })
        .map(|(i, _)| i)
        .collect();
    if sort {
        ids.sort_by_cached_key(|&i| list[i].title.to_lowercase())
    }
    ids
}
pub fn insert(queue: &mut Vec<Item>, mut t: Item, after: Option<usize>) {
    t.entry = unique();
    let index = after
        .map(|i| (i + 1).min(queue.len()))
        .unwrap_or(queue.len());
    queue.insert(index, t)
}
fn playback_queue(batch: &Batch, visible: &[usize], filtered: bool) -> Vec<Item> {
    let mut list: Vec<_> = visible.iter().map(|&i| batch.list[i].clone()).collect();
    // A filtered view is an explicit selection. Otherwise queue every remaining
    // favorite by ID, even if its title hasn't been requested by the list yet.
    if !filtered && let Some(ids) = &batch.favorites {
        list.extend(ids[batch.next_offset..].iter().map(|id| Item {
            entry: unique(),
            id: id.clone(),
            title: "Загрузка…".into(),
            deferred: true,
            ..Default::default()
        }));
    }
    list
}

fn resolve_entries(
    queue: &mut Vec<Item>,
    pos: &mut usize,
    entries: &HashSet<u64>,
    items: Vec<Item>,
) {
    let mut by_id: HashMap<_, _> = items.into_iter().map(|t| (t.id.clone(), t)).collect();
    let mut index = 0;
    queue.retain_mut(|t| {
        let before = index < *pos;
        if t.deferred && entries.contains(&t.entry) {
            if let Some(mut item) = by_id.remove(&t.id) {
                item.entry = t.entry;
                *t = item;
            } else {
                // A deleted track is absent from getTracks. Keep the playing
                // item anchored if it was further down the queue.
                if before {
                    *pos -= 1;
                }
                return false;
            }
        }
        index += 1;
        true
    });
}

impl App {
    pub fn resolve_queue(&mut self, start: usize) {
        let Some(api) = self.api.clone() else { return };
        let (entries, ids): (Vec<_>, Vec<_>) = self
            .queue
            .iter()
            .skip(start)
            .take(50)
            .filter(|t| t.deferred && self.panes.resolving.insert(t.entry))
            .map(|t| (t.entry, t.id.clone()))
            .unzip();
        if ids.is_empty() {
            return;
        }
        self.bus
            .work(move || Msg::QueueTracks(entries, api.resolve(&Page::Favorites, &ids)));
    }
    pub fn prefetch_queue(&mut self) {
        if let Some(i) =
            (self.pos + 1..=self.pos + 3).find(|&i| self.queue.get(i).is_some_and(|t| t.deferred))
        {
            self.resolve_queue(i);
        }
    }
    pub fn queue_tracks_loaded(&mut self, entries: Vec<u64>, result: api::Result<Vec<Item>>) {
        // Entries are unique per queue. A late page can never start a song
        // after Stop, a manual jump or replacing the queue.
        let entries: HashSet<_> = entries
            .into_iter()
            .filter(|e| self.panes.resolving.remove(e))
            .collect();
        if entries.is_empty() {
            return;
        }
        let requested = self.waiting
            && self
                .queue
                .get(self.pos)
                .is_some_and(|t| t.deferred && entries.contains(&t.entry));
        let items = match result {
            Ok(items) => items,
            Err(error) => {
                if requested {
                    self.waiting = false;
                    self.error = error;
                } else if self.page == Page::Queue {
                    self.error = error;
                }
                return;
            }
        };
        resolve_entries(&mut self.queue, &mut self.pos, &entries, items);
        if self.page == Page::Queue {
            self.batch.list = self.queue.clone();
        }
        if self.pos >= self.queue.len() {
            self.pos = self.queue.len().saturating_sub(1);
            if requested {
                self.waiting = false;
                if self.repeat == 2 || self.shuffle {
                    self.skip(false);
                }
            }
        } else if requested {
            self.play(self.pos);
        }
    }
    pub fn start_list(&mut self, first: usize) {
        self.choose_track(first, self.shuffle)
    }
    pub fn choose(&mut self, i: usize) {
        self.choose_track(i, false)
    }
    fn choose_track(&mut self, i: usize, random_start: bool) {
        let Some(t) = self.batch.list.get(i) else {
            return;
        };
        if let Some(target) = &t.target {
            self.open(target.clone());
            return;
        }
        if t.file.is_none() && self.guest() {
            self.error = LOGIN_LISTEN.into();
            return;
        }
        if self.page == Page::Queue {
            self.panes.next.clear();
            self.play(if random_start {
                rand::random_range(0..self.queue.len())
            } else {
                i
            });
            return;
        }
        let ids = visible(&self.batch.list, &self.panes.filter, self.panes.sort);
        let Some(index) = ids.iter().position(|&n| n == i) else {
            return;
        };
        self.radio.stop();
        self.queue = playback_queue(&self.batch, &ids, !self.panes.filter.is_empty());
        self.panes.resolving.clear();
        self.order.reset();
        self.panes.previous.clear();
        self.panes.next.clear();
        self.panes.playing = None;
        self.play(if random_start {
            rand::random_range(0..self.queue.len())
        } else {
            index
        })
    }
    pub fn play(&mut self, index: usize) {
        let Some(t) = self.queue.get(index) else {
            return;
        };
        if t.file.is_none() && self.guest() {
            self.error = LOGIN_LISTEN.into();
            return;
        }
        if let Some(id) = self.panes.playing
            && id != t.entry
        {
            self.panes.previous.push(id)
        }
        self.panes.playing = None;
        self.radio.advance = false;
        self.player.stop();
        self.panes.no_seek = false;
        self.player.pos = 0.;
        self.pos = index;
        self.error.clear();
        self.waiting = true;
        self.loaded = false;
        self.stream += 1;
        if t.deferred {
            self.resolve_queue(index);
            return;
        }
        let serial = self.stream;
        let api = self.api.clone();
        let t = t.clone();
        self.bus.work(move || {
            let result = if let Some(path) = t.file {
                player::file(&path)
            } else {
                api.ok_or_else(|| "Нет сессии".to_string())
                    .and_then(|a| a.playback(&t.id))
                    .and_then(player::stream)
            };
            Msg::Stream(serial, result)
        });
    }
    pub fn stop_playback(&mut self) {
        // Invalidate pending audio, recommendation and session retry messages.
        self.stream += 1;
        self.retry_stream = None;
        self.radio.serial += 1;
        self.radio.advance = false;
        self.radio.loading = false;
        self.radio.failed = None;
        self.player.stop();
        self.player.pos = 0.;
        self.waiting = false;
        self.loaded = false;
        self.panes.playing = None;
        self.panes.seek = None;
        self.panes.resume = 0.;
        self.panes.no_seek = false;
    }
    pub fn skip(&mut self, back: bool) {
        let n = self.queue.len();
        if n == 0 {
            return;
        }
        if back {
            let Some(id) = self.panes.previous.pop() else {
                if self.pos > 0 && !self.shuffle {
                    self.play(self.pos - 1);
                } else if self.loaded {
                    self.player.seek(self.stream, 0.);
                }
                return;
            };
            if let Some(entry) = self.panes.playing.take() {
                self.panes.next.push(entry)
            }
            if let Some(i) = self.queue.iter().position(|t| t.entry == id) {
                self.play(i)
            }
            return;
        }
        if self.radio.active.is_some()
            && self.pos + 1 >= n
            && !self.shuffle
            && self.panes.next.is_empty()
        {
            self.radio.advance = true;
            if !self.radio.loading {
                self.request_wave(false)
            }
            return;
        }
        let index = if let Some(i) = self
            .panes
            .next
            .pop()
            .and_then(|id| self.queue.iter().position(|t| t.entry == id))
        {
            i
        } else if self.shuffle && n > 1 {
            self.order.pick(self.pos, n)
        } else {
            (self.pos + 1) % n
        };
        self.play(index)
    }
    pub fn toggle(&mut self) {
        if self.waiting {
            return;
        }
        if self.loaded {
            self.player.toggle()
        } else if !self.queue.is_empty() {
            self.play(self.pos)
        } else if self.page == Page::Mix && !self.panes.full {
            self.request_wave(true)
        } else if let Some(i) = self.visible().get(self.panes.focus) {
            self.choose(*i)
        }
    }
    pub fn visible(&self) -> Vec<usize> {
        visible(&self.batch.list, &self.panes.filter, self.panes.sort)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn track(n: usize) -> Item {
        Item {
            entry: unique(),
            id: n.to_string(),
            title: format!("Track {n}"),
            ..Default::default()
        }
    }

    fn favorites() -> Batch {
        Batch {
            list: (1..=50).map(track).collect(),
            more: true,
            next_offset: 50,
            favorites: Some((1..=137).map(|id| id.to_string()).collect()),
            ..Default::default()
        }
    }

    #[test]
    fn favorites_continue_after_each_page_and_keep_ids_when_loaded_out_of_order() {
        let batch = favorites();
        let mut queue = playback_queue(&batch, &visible(&batch.list, "", false), false);
        assert_eq!(queue.len(), 137);
        let mut pos = 49;
        let entry = queue[50].entry;
        for start in [50, 100] {
            let end = (start + 50).min(queue.len());
            let entries = queue[start..end].iter().map(|t| t.entry).collect();
            let tracks = (start + 1..=end).rev().map(track).collect();
            resolve_entries(&mut queue, &mut pos, &entries, tracks);
        }
        assert_eq!(pos, 49);
        assert_eq!(queue[50].entry, entry);
        for (i, t) in queue.iter().enumerate() {
            assert!(!t.deferred);
            assert_eq!(t.title, format!("Track {}", i + 1));
        }
    }

    #[test]
    fn shuffle_uses_all_favorites_even_if_only_first_page_is_visible() {
        let batch = favorites();
        let queue = playback_queue(&batch, &visible(&batch.list, "", false), false);
        let mut order = shuffle::Order::default();
        order.set_mode(shuffle::Mode::NoRepeats);
        let mut pos = 0;
        let mut played = HashSet::from([queue[pos].id.clone()]);
        for _ in 1..queue.len() {
            pos = order.pick(pos, queue.len());
            assert!(played.insert(queue[pos].id.clone()));
        }
        assert_eq!(played.len(), 137);
        assert!(played.contains("137"));
    }

    #[test]
    fn unavailable_entries_preserve_current_and_late_results_do_not_mutate_new_queue() {
        let mut batch = favorites();
        batch.list.remove(10);
        let indices = visible(&batch.list, "", false);
        let mut queue = playback_queue(&batch, &indices, false);
        assert_eq!(queue[49].id, "51");
        let mut new_queue = playback_queue(&batch, &indices, false);
        let mut pos = 50;
        let entries = HashSet::from([queue[49].entry, queue[50].entry]);
        resolve_entries(&mut queue, &mut pos, &entries, vec![track(52)]);
        assert_eq!(pos, 49);
        assert_eq!(queue[pos].title, "Track 52");
        resolve_entries(&mut new_queue, &mut pos, &entries, vec![track(52)]);
        assert_eq!(new_queue[pos].id, "51");
        assert!(new_queue[pos].deferred);
        assert_eq!(playback_queue(&batch, &[0], true).len(), 1);
    }
    #[test]
    fn preserves_scene_when_using_album_art() {
        let prefs = serde_json::json!({"scene":0,"last_scene":9});
        let p = Panes::new(&prefs);
        assert_eq!((p.scene, p.last_scene), (0, 9));
        let p = Panes::new(&serde_json::json!({"scene":8}));
        assert_eq!((p.scene, p.last_scene), (8, 8));
        let p = Panes::new(&serde_json::json!({"planet":true}));
        assert_eq!((p.scene, p.last_scene), (1, 1));
    }
    #[test]
    fn entries() {
        let mut a = vec![
            Item {
                title: "Звук".into(),
                ..Default::default()
            },
            Item {
                title: "Ёж".into(),
                ..Default::default()
            },
        ];
        identify(&mut a);
        let first = a[0].clone();
        insert(&mut a, first.clone(), Some(0));
        insert(&mut a, first.clone(), None);
        assert_ne!(a[1].entry, first.entry);
        assert_ne!(a[3].entry, a[1].entry);
        assert_eq!(visible(&a, "ёж", true), [2]);
        assert_eq!(a[0].entry, first.entry);
    }
}

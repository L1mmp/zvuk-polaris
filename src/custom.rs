use super::{App, Msg, artwork, gif_color::Filter, imports, prefs};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

pub const FIRST: u8 = 128;
const MAX_FRAMES: usize = 1600;
type Files = BTreeMap<String, (u64, Option<SystemTime>)>;
#[derive(Clone)]
pub struct Clip {
    file: String,
    name: String,
    pub data: Arc<imports::Animation>,
}
#[derive(Clone, Copy)]
pub struct Editor {
    pub id: u8,
    pub draft: Filter,
    pub deleting: bool,
}
#[derive(Default)]
pub struct Catalog {
    pub filters: BTreeMap<String, Filter>,
    pub editor: Option<Editor>,
    pub clips: BTreeMap<u8, Clip>,
    pub ids: BTreeMap<String, u8>,
    files: Files,
    pub busy: bool,
    pub guide: bool,
    pub scroll: bool,
    pub to_top: bool,
    pub status: String,
    checked: Option<Instant>,
}
impl Catalog {
    pub fn from_settings(settings: &serde_json::Value) -> Self {
        let ids = serde_json::from_value(settings["gif_ids"].clone()).unwrap_or_default();
        let filters = serde_json::from_value(settings["gif_filters"].clone()).unwrap_or_default();
        Self {
            ids,
            filters,
            ..Default::default()
        }
    }
    pub fn filter(&self, id: u8) -> Filter {
        self.clips
            .get(&id)
            .and_then(|clip| self.filters.get(&clip.file))
            .copied()
            .unwrap_or_default()
    }
    pub fn edit(&mut self, id: u8, deleting: bool) {
        self.editor = Some(Editor {
            id,
            draft: self.filter(id),
            deleting,
        });
    }
    pub fn apply_filter(&mut self, id: u8, filter: Filter) {
        if let Some(clip) = self.clips.get(&id) {
            if filter == Filter::default() {
                self.filters.remove(&clip.file);
            } else {
                self.filters.insert(clip.file.clone(), filter);
            }
        }
    }

    pub fn name(&self, id: u8) -> &str {
        artwork::NAMES
            .get(id as usize)
            .copied()
            .or_else(|| self.clips.get(&id).map(|c| c.name.as_str()))
            .unwrap_or("GIF")
    }
    pub fn data(&self, id: u8) -> Option<Arc<imports::Animation>> {
        self.clips.get(&id).map(|c| c.data.clone())
    }
}
pub struct Loaded {
    files: Files,
    ids: BTreeMap<String, u8>,
    clips: BTreeMap<u8, Clip>,
    selected: Option<u8>,
    status: String,
}
fn folder() -> PathBuf {
    prefs().with_file_name("animations")
}

fn add(dir: &Path, src: &Path) -> Result<String, String> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Не удалось прочитать имя файла")?;
    if !src
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("gif"))
    {
        return Err("Выберите GIF".into());
    }
    if src.parent() == Some(dir) {
        return Ok(name.to_owned());
    }
    // Validate before writing. Never replace an unrelated file with the same name.
    imports::decode(src)?;
    let dest = dir.join(name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "GIF с таким именем уже есть. Переименуйте файл."
            } else {
                "Не удалось создать файл в библиотеке"
            }
        })?;
    let result = fs::File::open(src).and_then(|mut source| std::io::copy(&mut source, &mut file));
    if result.is_err() {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err("Не удалось скопировать GIF".into());
    }
    Ok(name.to_owned())
}

// Only a file observed by the catalog may be moved. The scanner is non-recursive.
fn archive(dir: &Path, file: &str, stamp: (u64, Option<SystemTime>)) -> Result<(), String> {
    let name = Path::new(file);
    if name.file_name() != Some(name.as_os_str())
        || !name
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("gif"))
    {
        return Err("Не удалось проверить имя GIF.".into());
    }
    let source = dir.join(name);
    let meta = source
        .symlink_metadata()
        .map_err(|_| "Файл недоступен. Обновите список.")?;
    if !meta.file_type().is_file() || (meta.len(), meta.modified().ok()) != stamp {
        return Err("Файл изменился. Обновите список и повторите.".into());
    }
    let removed = dir.join("Удалённые");
    fs::create_dir_all(&removed).map_err(|_| "Не удалось создать папку «Удалённые».")?;
    if !removed
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_dir())
    {
        return Err("Не удалось проверить папку «Удалённые».".into());
    }
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    for n in 0..10000 {
        let target = if n == 0 {
            removed.join(name)
        } else {
            removed.join(format!("{stem} ({n}).gif"))
        };
        if target
            .try_exists()
            .map_err(|_| "Не удалось проверить папку «Удалённые».")?
        {
            continue;
        }
        return fs::rename(&source, target)
            .map_err(|_| "Не удалось переместить GIF в «Удалённые».".into());
    }
    Err("Слишком много одноимённых файлов в «Удалённых».".into())
}

fn scan(
    dir: &Path,
    mut old: Catalog,
    import: Option<String>,
    force: bool,
) -> Result<Option<Loaded>, String> {
    let files: Files = fs::read_dir(dir)
        .map_err(|_| "Не удалось открыть папку анимаций")?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.extension()?.eq_ignore_ascii_case("gif") || !entry.file_type().ok()?.is_file()
            {
                return None;
            }
            let m = entry.metadata().ok()?;
            Some((
                entry.file_name().into_string().ok()?,
                (m.len(), m.modified().ok()),
            ))
        })
        .collect();
    if !force
        && import.is_none()
        && files == old.files
        && (old.ids.is_empty() || !old.clips.is_empty())
    {
        return Ok(None);
    }
    old.ids
        .retain(|file, id| *id >= FIRST && files.contains_key(file));
    let mut loaded = Loaded {
        files,
        ids: BTreeMap::new(),
        clips: BTreeMap::new(),
        selected: None,
        status: String::new(),
    };
    let mut frames = 0;
    for (name, stamp) in &loaded.files {
        let existing = old.ids.get(name).copied();
        let id = existing.or_else(|| {
            (FIRST..=u8::MAX)
                .find(|n| !old.ids.values().any(|id| id == n) && !loaded.clips.contains_key(n))
        });
        let Some(id) = id else {
            loaded.status = "Достигнут предел библиотеки в 128 GIF".into();
            break;
        };
        let cached = existing
            .and_then(|i| old.clips.remove(&i))
            .filter(|_| old.files.get(name) == Some(stamp));
        let path = dir.join(name);
        let data = if let Some(c) = cached {
            c.data
        } else {
            match imports::decode(&path) {
                Ok(data) => Arc::new(data),
                Err(e) => {
                    loaded.status = format!("{name} · {e}");
                    continue;
                }
            }
        };
        frames += data.frames.len();
        if frames > MAX_FRAMES {
            loaded.status =
                format!("Не загружен {name}. В библиотеке помещается до {MAX_FRAMES} кадров.");
            break;
        }
        let title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(40)
            .collect();
        loaded.clips.insert(
            id,
            Clip {
                file: name.clone(),
                name: title,
                data,
            },
        );
        loaded.ids.insert(name.clone(), id);
        if import.as_ref() == Some(name) {
            loaded.selected = Some(id);
        }
    }
    if loaded.status.is_empty() {
        loaded.status = if let Some(id) = loaded.selected {
            format!("Добавлено · {}", loaded.clips[&id].name)
        } else if force {
            format!("Загружено GIF · {}", loaded.clips.len())
        } else {
            String::new()
        };
    }
    Ok(Some(loaded))
}

impl App {
    pub fn remove_animation(&mut self, id: u8) {
        if self.custom.busy {
            return;
        }
        let Some(clip) = self.custom.clips.get(&id) else {
            return;
        };
        let Some(&stamp) = self.custom.files.get(&clip.file) else {
            return;
        };
        if let Err(message) = archive(&folder(), &clip.file, stamp) {
            self.custom.status = message;
            return;
        }
        let status = format!("«{}» перемещена в «Удалённые»", clip.name);
        let mut files = std::mem::take(&mut self.custom.files);
        let mut ids = self.custom.ids.clone();
        files.remove(&clip.file);
        ids.remove(&clip.file);
        let mut clips = std::mem::take(&mut self.custom.clips);
        clips.remove(&id);
        self.animations_loaded(Ok(Some(Loaded {
            files,
            ids,
            clips,
            selected: None,
            status,
        })));
    }
    pub fn import_animation(&mut self) {
        self.scan_animations(true, true);
    }
    pub fn rescan_animations(&mut self) {
        self.scan_animations(false, true);
    }
    pub fn open_animation_folder(&mut self) {
        let dir = folder();
        if fs::create_dir_all(&dir).is_err()
            || std::process::Command::new("explorer.exe")
                .arg(dir)
                .spawn()
                .is_err()
        {
            self.custom.status = "Не удалось открыть папку анимаций".into();
        }
    }
    pub fn check_animations(&mut self, ctx: &eframe::egui::Context) {
        if self.custom.editor.is_some() {
            return;
        }
        let gallery = self.settings && self.preferences_tab == 0;
        let interval = Duration::from_secs(if gallery { 3 } else { 15 });
        if gallery {
            ctx.request_repaint_after(interval);
        }
        if self.custom.checked.is_none_or(|t| t.elapsed() >= interval) {
            self.scan_animations(false, false);
        }
    }
    fn scan_animations(&mut self, pick: bool, force: bool) {
        if self.custom.busy {
            return;
        }
        self.custom.busy = true;
        self.custom.checked = Some(Instant::now());
        let old = Catalog {
            ids: self.custom.ids.clone(),
            files: self.custom.files.clone(),
            clips: self.custom.clips.clone(),
            ..Default::default()
        };
        self.bus.work(move || {
            Msg::Animations((|| {
                let dir = folder();
                fs::create_dir_all(&dir).map_err(|_| "Не удалось создать папку анимаций")?;
                let import = if pick {
                    let Some(src) = rfd::FileDialog::new()
                        .add_filter("Анимация GIF", &["gif"])
                        .pick_file()
                    else {
                        return Ok(None);
                    };
                    Some(add(&dir, &src)?)
                } else {
                    None
                };
                scan(&dir, old, import, force)
            })())
        });
    }
    pub fn animations_loaded(&mut self, result: Result<Option<Loaded>, String>) {
        self.custom.busy = false;
        self.custom.checked = Some(Instant::now());
        let loaded = match result {
            Ok(Some(data)) => data,
            Ok(None) => return,
            Err(e) => {
                self.custom.status = e;
                return;
            }
        };
        let mut removed = Vec::new();
        for (name, id) in &self.custom.ids {
            if loaded.ids.get(name) != Some(id) {
                removed.push(*id);
            }
        }
        if self.custom.editor.is_some_and(|e| removed.contains(&e.id)) {
            self.custom.editor = None;
        }
        self.custom
            .filters
            .retain(|name, _| loaded.files.contains_key(name));
        let p = &mut self.panes;
        if removed.contains(&p.last_scene) {
            p.last_scene = 1;
        }
        if removed.contains(&p.scene) {
            p.scene = p.last_scene;
        }
        let mix = &mut p.mix;
        mix.selected.retain(|id| !removed.contains(id));
        if mix.selected.is_empty() {
            mix.selected.push(p.last_scene);
        }
        if !mix.selected.contains(&mix.current) {
            mix.current = mix.selected[0];
            mix.restart();
        } else if !removed.is_empty() {
            mix.restart();
        }
        mix.set_custom_cycles(
            loaded
                .clips
                .iter()
                .map(|(id, clip)| (*id, clip.data.duration))
                .collect(),
        );
        if let Some(id) = loaded.selected {
            if mix.enabled {
                if !mix.selected.contains(&id) {
                    mix.selected.push(id);
                }
                mix.current = id;
                mix.restart();
            } else {
                p.scene = id;
                p.last_scene = id;
            }
            if p.mode == 2 {
                p.mode = 1;
            }
            if p.orbit_motion == 0 {
                p.orbit_motion = 1;
            }
        }
        let save = self.custom.ids != loaded.ids || loaded.selected.is_some();
        self.custom.files = loaded.files;
        self.custom.ids = loaded.ids;
        self.custom.clips = loaded.clips;
        self.custom.status = loaded.status;
        if let Some(id) = loaded.selected {
            self.custom.edit(id, false);
            self.custom.scroll = true;
        }
        self.art.invalidate_imports();
        if save {
            self.save_settings();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_only_moves_the_chosen_copy_and_never_replaces_an_older_one() {
        let dir = std::env::temp_dir().join(format!("polaris-archive-{}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        let demo = dir.join("pulse.gif");
        fs::write(&demo, crate::imports::tests::gif(&[(50, [255; 4]); 60])).unwrap();
        let file = add(&dir, &demo).unwrap();
        let loaded = scan(&dir, Catalog::default(), None, false)
            .unwrap()
            .unwrap();
        let stamp = loaded.files[&file];
        assert!(archive(&dir, "../pulse.gif", stamp).is_err());
        assert!(archive(&dir, &file, (0, None)).is_err());
        let trash = dir.join("Удалённые");
        fs::create_dir(&trash).unwrap();
        fs::write(trash.join(&file), b"previous").unwrap();
        archive(&dir, &file, stamp).unwrap();
        assert_eq!(fs::read(trash.join(&file)).unwrap(), b"previous");
        let archived = trash.join("pulse (1).gif");
        assert_eq!(
            fs::read(&archived).unwrap(),
            crate::imports::tests::gif(&[(50, [255; 4]); 60])
        );
        assert!(
            scan(&dir, Catalog::default(), None, true)
                .unwrap()
                .unwrap()
                .clips
                .is_empty()
        );
        fs::remove_file(archived).unwrap();
        fs::remove_file(trash.join(file)).unwrap();
        fs::remove_dir(trash).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn gif_discovery_selection_and_removal_are_stable() {
        let dir = std::env::temp_dir().join(format!("polaris-test-{}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        let demo = dir.join("pulse.gif");
        fs::write(&demo, crate::imports::tests::gif(&[(50, [255; 4]); 60])).unwrap();
        let file = add(&dir, &demo).unwrap();
        let loaded = scan(&dir, Catalog::default(), Some(file.clone()), false)
            .unwrap()
            .unwrap();
        assert_eq!(loaded.selected, Some(FIRST));
        assert_eq!(loaded.clips[&FIRST].data.frames.len(), 60);
        let mut settings = serde_json::json!({"gif_ids":loaded.ids,"scene":FIRST,"scene_mix":{"enabled":true,"selected":[FIRST,1],"current":FIRST,"change":"Cycle"}});
        let mut panes = crate::library::Panes::new(&settings);
        assert_eq!(panes.scene, FIRST);
        assert_eq!(panes.mix.current, FIRST);
        panes
            .mix
            .set_custom_cycles([(FIRST, loaded.clips[&FIRST].data.duration)].into());
        assert_eq!(panes.mix.period(), 3.);
        let image = artwork::thumbnail(
            FIRST,
            Some(loaded.clips[&FIRST].data.clone()),
            Default::default(),
        );
        assert!(image.pixels.iter().any(|c| c.a() != 0));
        fs::copy(&demo, dir.join("a.gif")).unwrap();
        let refreshed = scan(&dir, Catalog::from_settings(&settings), None, false)
            .unwrap()
            .unwrap();
        assert_eq!(refreshed.ids[&file], FIRST);
        assert_ne!(refreshed.ids["a.gif"], FIRST);
        let mut catalog = Catalog {
            clips: refreshed.clips,
            ..Default::default()
        };
        catalog.edit(FIRST, false);
        let mut filter = catalog.editor.unwrap().draft;
        filter.mode = crate::gif_color::Mode::Selective;
        filter.selected[9] = true;
        filter.hide_others = false;
        catalog.apply_filter(FIRST, filter);
        settings["gif_filters"] = serde_json::to_value(&catalog.filters).unwrap();
        let mut restored = Catalog::from_settings(&settings);
        restored.clips = catalog.clips;
        assert_eq!(restored.filter(FIRST), filter);
        assert_eq!(restored.filter(refreshed.ids["a.gif"]), Filter::default());
        fs::remove_file(dir.join("a.gif")).unwrap();
        fs::remove_file(dir.join(file)).unwrap();
        let empty = scan(&dir, Catalog::from_settings(&settings), None, false)
            .unwrap()
            .unwrap();
        assert!(empty.ids.is_empty());
        settings["gif_ids"] = serde_json::json!({});
        assert_eq!(crate::library::Panes::new(&settings).scene, 1);
        fs::remove_dir(dir).unwrap();
    }
}

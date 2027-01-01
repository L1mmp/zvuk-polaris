#![windows_subsystem = "windows"]
mod api;
mod artwork;
mod auth;
mod custom;
mod finish;
mod gif_color;
mod imports;
mod instance;
mod library;
mod listening;
mod palette;
mod player;
mod radio;
mod scene_mix;
mod shuffle;
mod taskbar;
mod transfer;
mod tray_art;
mod tray_popup;
mod view;
mod wave;
use api::{Api, Batch, Item, Page};
use eframe::egui::{self, ViewportCommand as Cmd};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc},
    time::Duration,
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

const LOGIN_LISTEN: &str = "Войдите в Звук для прослушивания.";
const LOGIN_HEART: &str = "Войдите, чтобы сохранять треки.";
enum Msg {
    Transfer(view::TransferEvent),
    Animations(Result<Option<custom::Loaded>, String>),
    Stats(u64, listening::Stats),
    Avatar(u64, Option<egui::ColorImage>),
    Profile(u64, serde_json::Value),
    Host(u64, String),
    Results(u64, usize, api::Result<Batch>),
    QueueTracks(Vec<u64>, api::Result<Vec<Item>>),
    Hearts(u64, api::Result<Vec<String>>),
    Like(String, bool, api::Result<()>),
    Stream(u64, api::Result<player::Audio>),
    Started(u64, f32),
    Position(u64, f32, bool, [f32; 32]),
    Ended(u64),
    AudioError,
    Wave(u64, bool, wave::Options, api::Result<Vec<Item>>),
    SeekError(u64),
    Files(Vec<Item>),
    Cover(String, Option<egui::ColorImage>),
    Restore,
    Quit,
    Toggle,
    Prev,
    Next,
    Stop,
}
#[derive(Clone)]
struct Bus(
    mpsc::Sender<Msg>,
    egui::Context,
    Arc<std::sync::atomic::AtomicIsize>,
);
impl Bus {
    fn send(&self, m: Msg) {
        if self.0.send(m).is_ok() {
            self.wake()
        }
    }
    fn wake(&self) {
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{PostMessageW, WM_PAINT},
        };
        let hidden = self.2.load(std::sync::atomic::Ordering::Acquire);
        // RedrawWindow skips invisible windows. Post to our own winit window so
        // playback, asynchronous completion and restore still reach App::update.
        if hidden != 0
            && unsafe {
                PostMessageW(
                    Some(HWND(hidden as *mut _)),
                    WM_PAINT,
                    Default::default(),
                    Default::default(),
                )
            }
            .is_ok()
        {
            return;
        }
        self.1.request_repaint();
    }
    fn work(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let bus = self.clone();
        std::thread::spawn(move || bus.send(f()));
    }
}
struct App {
    bus: Bus,
    rx: mpsc::Receiver<Msg>,
    tray: Option<TrayIcon>,
    quitting: bool,
    taskbar: taskbar::Taskbar,
    popup: tray_popup::Popup,
    tray_design: usize,
    finish: finish::Finish,
    texture_strength: u8,
    auth: Option<auth::Login>,
    attempt: u64,
    api: Option<Api>,
    init: bool,
    page: Page,
    history: Vec<Page>,

    query: String,
    artist_offset: usize,
    serial: u64,
    loading: bool,
    batch: Batch,
    liked: HashSet<String>,
    pending: HashSet<String>,
    queue: Vec<Item>,
    pos: usize,
    stream: u64,
    retry_stream: Option<u64>,
    waiting: bool,
    loaded: bool,
    player: player::Player,
    volume: f32,
    unmute: f32,
    repeat: u8,
    shuffle: bool,
    order: shuffle::Order,

    error: String,
    settings: bool,
    preferences_tab: usize,
    accent: usize,
    avatar: Option<egui::ColorImage>,
    transfer: view::Transfer,
    custom: custom::Catalog,
    stats: Option<listening::Stats>,
    stats_pending: bool,
    hearts_loaded: bool,
    motion: bool,
    effects: bool,
    to_tray: bool,
    radio: radio::State,
    panes: library::Panes,
    art: view::Art,
    covers: HashMap<String, Option<egui::ColorImage>>,
    downloader: mpsc::Sender<String>,
}

fn tray(bus: Bus, design: usize) -> Option<TrayIcon> {
    let menu = Menu::new();
    let open = MenuItem::new("Открыть Звук", true, None);
    let play = MenuItem::new("Играть / Пауза", true, None);
    let prev = MenuItem::new("Предыдущий трек", true, None);
    let next = MenuItem::new("Следующий трек", true, None);
    let stop = MenuItem::new("Стоп", true, None);
    let quit = MenuItem::new("Выход", true, None);
    menu.append_items(&[&open, &prev, &play, &stop, &next, &quit])
        .ok()?;
    let p = bus.clone();
    let ids = (
        play.id().clone(),
        quit.id().clone(),
        prev.id().clone(),
        next.id().clone(),
        stop.id().clone(),
    );
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        p.send(if e.id == ids.0 {
            Msg::Toggle
        } else if e.id == ids.1 {
            Msg::Quit
        } else if e.id == ids.2 {
            Msg::Prev
        } else if e.id == ids.3 {
            Msg::Next
        } else if e.id == ids.4 {
            Msg::Stop
        } else {
            Msg::Restore
        })
    })));
    TrayIconEvent::set_event_handler(Some(move |e| {
        tray_popup::event(&e);
        if matches!(
            e,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            bus.send(Msg::Restore)
        }
    }));
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(tray_art::tray_icon(design))
        .build()
        .ok()
}
fn downloads(bus: Bus) -> mpsc::Sender<String> {
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let Ok(http) = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
        else {
            return;
        };
        for url in rx {
            let image = (|| {
                let mut buf = Vec::new();
                if let Some(path) = url.strip_prefix("local:") {
                    use lofty::file::TaggedFileExt;
                    let file = lofty::read_from_path(path).ok()?;
                    let bytes = file
                        .primary_tag()
                        .or_else(|| file.first_tag())?
                        .pictures()
                        .first()?
                        .data();
                    if bytes.len() > 12_000_000 {
                        return None;
                    }
                    buf.extend_from_slice(bytes);
                } else {
                    let link = reqwest::Url::parse(&url).ok()?;
                    let host = link.host_str()?;
                    if link.scheme() != "https"
                        || !(host.ends_with(".zvuk.com")
                            || (host == "zvuk.com" && link.path().starts_with("/static/")))
                    {
                        return None;
                    }
                    let res = http.get(link).send().ok()?.error_for_status().ok()?;
                    use std::io::Read;
                    res.take(2_000_000).read_to_end(&mut buf).ok()?;
                }
                let mut reader = image::ImageReader::new(std::io::Cursor::new(buf))
                    .with_guessed_format()
                    .ok()?;
                let mut limits = image::Limits::default();
                limits.max_alloc = Some(96 * 1024 * 1024);
                reader.limits(limits);
                let thumb = reader.decode().ok()?.thumbnail(256, 256).to_rgba8();
                Some(egui::ColorImage::from_rgba_unmultiplied(
                    [thumb.width() as usize, thumb.height() as usize],
                    &thumb,
                ))
            })();
            bus.send(Msg::Cover(url, image));
        }
    });
    tx
}
fn prefs() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("ZvukNocturne/native.json")
}
fn motion_allowed() -> bool {
    use windows::Win32::UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::*,
    };
    let mut anim = 1i32;
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: SPI writes a BOOL and a sized HIGHCONTRASTW into live stack variables.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::addr_of_mut!(anim).cast()),
            Default::default(),
        );
        let _ = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(std::ptr::addr_of_mut!(hc).cast()),
            Default::default(),
        );
    }
    anim != 0 && !hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}
impl App {
    fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let bus = Bus(tx, ctx.clone(), Default::default());
        let player = player::Player::new(bus.clone());
        let settings: serde_json::Value = std::fs::read(prefs())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let accent = settings["accent"]
            .as_u64()
            .map(|n| n as usize)
            .filter(|n| *n < palette::NAMES.len())
            .unwrap_or_default();
        let tray_design = settings["tray_design"]
            .as_u64()
            .map(|n| n as usize)
            .filter(|n| *n < tray_art::NAMES.len())
            .unwrap_or_default();
        let texture_strength = settings["texture"].as_u64().unwrap_or(1).min(2) as u8;
        let art = view::Art::new(ctx);
        palette::apply(ctx, accent);
        Self {
            taskbar: Default::default(),
            popup: Default::default(),
            tray_design,
            finish: Default::default(),
            texture_strength,
            quitting: false,
            tray: tray(bus.clone(), tray_design),
            downloader: downloads(bus.clone()),
            bus,
            rx,
            auth: None,
            attempt: 0,
            api: None,
            init: true,
            page: Page::Home,
            history: vec![],

            query: String::new(),
            artist_offset: 0,
            serial: 0,
            loading: false,
            batch: Batch::default(),
            liked: HashSet::new(),
            pending: HashSet::new(),
            queue: vec![],
            pos: 0,
            stream: 0,
            retry_stream: None,
            waiting: false,
            loaded: false,
            player,
            volume: settings["volume"].as_f64().unwrap_or(0.7).clamp(0., 1.) as f32,
            unmute: 0.7,
            repeat: 0,
            shuffle: false,
            order: shuffle::Order::from_prefs(&settings["shuffle_mode"]),

            error: String::new(),
            settings: false,
            motion: motion_allowed(),
            effects: settings["effects"] != false,
            to_tray: settings["tray"] != false,
            radio: radio::State::from_prefs(&settings),
            panes: library::Panes::new(&settings),
            art,
            accent,
            avatar: None,
            transfer: Default::default(),
            custom: custom::Catalog::from_settings(&settings),
            stats: None,
            stats_pending: false,
            hearts_loaded: false,
            preferences_tab: 0,
            covers: HashMap::new(),
        }
    }
    fn set_icon(&mut self, ctx: &egui::Context, design: usize) {
        if let Some(tray) = &self.tray
            && tray.set_icon(Some(tray_art::tray_icon(design))).is_err()
        {
            self.error = "Не удалось обновить значок трея.".into();
            return;
        }
        self.tray_design = design;
        ctx.send_viewport_cmd(Cmd::Icon(Some(Arc::new(egui::IconData {
            rgba: tray_art::rgba(design),
            width: 32,
            height: 32,
        }))));
    }
    fn save_settings(&self) {
        let data = serde_json::json!({"shuffle_mode":self.order.mode(),"gif_ids":self.custom.ids,"gif_filters":self.custom.filters,"scene_mix":self.panes.mix,"tray_design":self.tray_design,"texture":self.texture_strength,"accent":self.accent,"last_scene":self.panes.last_scene,"wave":self.radio.draft,"detail":self.panes.detail,"animation":self.panes.animation,"scene":self.panes.scene,"orbit_motion":self.panes.orbit_motion,"volume":self.volume,"effects":self.effects,"tray":self.to_tray,"lists":self.panes.lists,"mode":self.panes.mode,"patterns":self.panes.patterns,"spectrum":self.panes.spectrum});
        let _ = std::fs::create_dir_all(prefs().parent().unwrap());
        if std::fs::write(prefs().with_extension("tmp"), data.to_string()).is_ok() {
            let _ = std::fs::rename(prefs().with_extension("tmp"), prefs());
        }
    }
    fn guest(&self) -> bool {
        self.api.as_ref().is_none_or(|a| a.guest)
    }
    fn login(&mut self, frame: &eframe::Frame, interactive: bool) {
        self.transfer.reset();
        self.attempt += 1;
        self.stats_pending = false;
        self.error.clear();
        match auth::Login::start(frame, self.bus.clone(), interactive, self.attempt) {
            Ok(login) => self.auth = Some(login),
            Err(e) => self.error = e,
        }
    }
    fn open(&mut self, page: Page) {
        if matches!(&page, Page::Search(_)) {
            self.artist_offset = 0;
        }
        self.settings = false;
        if self.page != page {
            self.history.push(self.page.clone());
            self.page = page;
        }
        self.refresh()
    }
    fn refresh(&mut self) {
        self.serial += 1;
        self.panes.focus = 0;
        self.panes.keyboard_focus = false;
        self.panes.full = false;
        self.panes.filter.clear();
        self.panes.find = false;

        self.loading = false;
        self.error.clear();
        if let Page::Search(q) = &self.page {
            self.query.clone_from(q);
        }
        self.batch = Batch::default();
        if self.page == Page::Mix {
            return;
        }
        if self.page == Page::Queue {
            self.batch.list = self.queue.clone();
            return;
        }
        if let Page::Local(name) = &self.page {
            self.batch.list = self.panes.lists.get(name).cloned().unwrap_or_default();
            library::identify(&mut self.batch.list);
            return;
        }
        if self.page == Page::Picks {
            self.batch.list = (0..6)
                .map(|i| Item {
                    title: api::PICKS[i].0.into(),
                    target: Some(Page::pick(i)),
                    ..Default::default()
                })
                .collect();
            return;
        }
        if self.page.private() && self.guest() {
            return;
        }
        self.load()
    }
    fn load(&mut self) {
        let Some(api) = self.api.clone() else { return };
        self.loading = true;
        let (serial, page, offset) = (self.serial, self.page.clone(), self.batch.next_offset);
        let favorites = self.batch.favorites.clone();
        self.bus
            .work(move || Msg::Results(serial, offset, api.load(&page, offset, favorites)));
    }
    fn heart(&mut self, id: String) {
        if self.guest() {
            self.error = LOGIN_HEART.into();
            return;
        }
        if !self.pending.insert(id.clone()) {
            return;
        }
        let add = !self.liked.contains(&id);
        let api = self.api.clone().unwrap();
        self.bus.work(move || {
            let res = api.like(&id, add);
            Msg::Like(id, add, res)
        });
    }
    fn handle(&mut self, m: Msg, ctx: &egui::Context) {
        match m {
            Msg::Host(n, h) if self.attempt == n => {
                if let Some(a) = &mut self.auth {
                    a.navigate(h)
                }
            }
            Msg::Transfer(e) => self.transfer_event(e),
            Msg::Animations(r) => self.animations_loaded(r),
            Msg::Stats(n, stats) if self.attempt == n && !self.guest() => {
                self.stats = Some(stats);
                self.stats_pending = false;
            }
            Msg::Avatar(n, avatar) if self.attempt == n => self.avatar = avatar,
            Msg::Profile(n, v) if self.attempt == n => {
                if let Some(a) = self.auth.take() {
                    let retry = self.retry_stream.take() == Some(self.stream);
                    let result = a.session(&v);
                    drop(a);
                    match result {
                        Ok(api) => {
                            self.liked.clear();
                            self.hearts_loaded = false;
                            self.stats = None;
                            self.stats_pending = false;
                            if !api.guest {
                                let copy = api.clone();
                                self.bus.work(move || {
                                    Msg::Hearts(n, copy.collection(&Page::Favorites))
                                });
                            }
                            self.avatar = None;
                            if !api.guest {
                                let photos = api.clone();
                                self.bus.work(move || Msg::Avatar(n, photos.avatar()));
                            }
                            self.api = Some(api);
                            if retry {
                                self.waiting = false;
                                if self.guest() {
                                    self.error = LOGIN_LISTEN.into()
                                } else {
                                    self.play(self.pos)
                                }
                            } else if !matches!(
                                self.page,
                                Page::Queue | Page::Local(_) | Page::Picks
                            ) {
                                self.refresh();
                            }
                        }
                        Err(e) => {
                            if retry {
                                self.waiting = false;
                            }
                            self.error = match v["error"].as_str() {
                                Some("guest") => {
                                    "Звук пока не подтвердил вход. Повторите попытку.".into()
                                }
                                Some("button") => {
                                    "Не удалось открыть форму Звук ID. Повторите вход.".into()
                                }
                                Some(_) => {
                                    "Не удалось получить профиль Звука. Повторите вход.".into()
                                }
                                None => e,
                            }
                        }
                    }
                }
            }
            Msg::Hearts(n, result) if n == self.attempt => match result {
                Ok(ids) => {
                    self.liked = ids.into_iter().collect();
                    self.hearts_loaded = true;
                }
                Err(e) => self.error = e,
            },
            Msg::Results(n, offset, result) if n == self.serial => {
                self.loading = false;
                match result {
                    Ok(mut b) => {
                        if self.page == Page::Favorites {
                            self.liked.extend(b.list.iter().map(|t| t.id.clone()))
                        }
                        library::identify(&mut b.list);
                        if offset == 0 {
                            self.batch.artists = b.artists;
                            self.batch.artist = b.artist;
                        }
                        self.batch.favorites = b.favorites;
                        self.batch.next_offset = b.next_offset;
                        self.batch.more = b.more;
                        self.batch.list.append(&mut b.list);
                    }
                    Err(e) => self.error = e,
                }
            }
            Msg::Like(id, add, result) => {
                self.pending.remove(&id);
                match result {
                    Ok(()) => {
                        if add {
                            self.liked.insert(id);
                        } else {
                            self.liked.remove(&id);
                        }
                        if self.page == Page::Favorites {
                            self.refresh()
                        }
                    }
                    Err(e) => self.error = e,
                }
            }
            Msg::QueueTracks(entries, result) => self.queue_tracks_loaded(entries, result),
            Msg::Stream(n, result) if n == self.stream => match result {
                Ok(audio) => self.player.start(n, audio, self.volume),
                Err(e) => {
                    self.waiting = false;
                    self.error = e;
                    if self.pos + 1 < self.queue.len() && self.queue[self.pos].file.is_some() {
                        let error = self.error.clone();
                        self.play(self.pos + 1);
                        self.error = error;
                    }
                }
            },
            Msg::Started(n, len) if n == self.stream => {
                self.waiting = false;
                self.loaded = true;
                self.player.active = true;
                if !self.shuffle {
                    self.prefetch_queue();
                }
                if let Some(t) = self.queue.get_mut(self.pos) {
                    self.panes.mix.started(t.entry);
                    self.panes.playing = Some(t.entry);
                    if len > 0. {
                        t.duration = len.round() as u64;
                    }
                }
                if self.radio.active.is_some()
                    && self.pos + 3 >= self.queue.len()
                    && !self.radio.loading
                {
                    self.request_wave(false);
                }
                if self.panes.resume > 0. {
                    self.player.seek(n, self.panes.resume);
                    self.panes.resume = 0.;
                }
            }
            Msg::Position(n, t, active, levels) if n == self.stream => {
                self.player.active = active;
                self.player.pos = t;
                self.player.levels = levels;
            }
            Msg::AudioError => {
                self.waiting = false;
                self.loaded = false;
                self.panes.playing = None;
                self.player.active = false;
                self.panes.device_error = true;
                self.error = "Устройство вывода недоступно. Проверьте подключение.".into()
            }
            Msg::SeekError(id) if id == self.stream => {
                self.panes.no_seek = true;
                self.error = "Перемотка недоступна для этого источника.".into()
            }
            Msg::Ended(n) if self.loaded && n == self.stream => {
                if self.repeat == 1 {
                    self.play(self.pos)
                } else if self.shuffle || self.pos + 1 < self.queue.len() || self.repeat == 2 {
                    self.skip(false)
                } else if self.radio.active.is_some() {
                    self.loaded = false;
                    self.player.stop();
                    self.panes.playing = None;
                    self.radio.advance = true;
                    if !self.radio.loading {
                        self.request_wave(false)
                    }
                } else {
                    self.loaded = false;
                    self.player.stop();
                    self.panes.playing = None;
                }
            }
            Msg::Files(files) => {
                if !files.is_empty() {
                    let name = "Свои файлы".to_string();
                    self.panes
                        .lists
                        .entry(name.clone())
                        .or_default()
                        .extend(files);
                    self.open(Page::Local(name));
                    self.save_settings()
                }
            }
            Msg::Cover(url, image) => {
                if let Some(entry) = self.covers.get_mut(&url) {
                    *entry = image
                }
            }
            Msg::Wave(n, fresh, options, result) if n == self.radio.serial => {
                self.wave_results(fresh, options, result)
            }
            Msg::Restore => {
                self.panes.hidden = false;
                ctx.send_viewport_cmd(Cmd::Visible(true));
                ctx.send_viewport_cmd(Cmd::Minimized(false));
                ctx.send_viewport_cmd(Cmd::Focus);
            }
            Msg::Toggle => self.toggle(),
            Msg::Next => self.skip(false),
            Msg::Prev => self.skip(true),
            Msg::Stop => self.stop_playback(),
            Msg::Quit => {
                self.shutdown();
                ctx.send_viewport_cmd(Cmd::Close);
                // eframe consumes Close on the next frame, even when invisible.
                self.bus.wake();
            }
            _ => (),
        }
    }

    fn shutdown(&mut self) {
        self.quitting = true;
        self.transfer.reset();
        self.stop_playback();
        self.save_settings();
        self.popup = Default::default();
        self.tray = None;
        self.auth = None;
    }
}
impl eframe::App for App {
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.bus.2.store(0, std::sync::atomic::Ordering::Release);
        if let Some(gl) = gl {
            self.finish.destroy(gl)
        }
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.quitting {
            return;
        }
        if self.init {
            self.init = false;
            if self.tray_design != 0 {
                self.set_icon(ctx, self.tray_design);
            }
            let sign_in = std::env::args_os().any(|arg| arg == "--login");
            if sign_in {
                self.page = Page::Favorites;
            }
            if std::env::args_os().any(|arg| arg == "--wave") {
                self.page = Page::Mix;
            }
            if std::env::args_os().any(|arg| arg == "--favorites") {
                self.page = Page::Favorites;
            }
            if std::env::args_os().any(|arg| arg == "--planet") {
                self.panes.mode = 1;
                self.panes.mix.enabled = false;
                self.panes.scene = 1;
                self.panes.last_scene = 1;
                self.panes.orbit_motion = 1;
            }
            let import = std::env::args_os().any(|arg| arg == "--import");
            self.settings = import || std::env::args_os().any(|arg| arg == "--settings");
            if std::env::args_os().any(|arg| arg == "--gifs") {
                self.settings = true;
                self.preferences_tab = 0;
                self.custom.scroll = true;
            }
            if std::env::args_os().any(|arg| arg == "--profile") {
                self.settings = true;
                self.preferences_tab = 2;
            }
            if import {
                self.preferences_tab = 4;
            }
            self.login(frame, sign_in);
        }
        while let Ok(m) = self.rx.try_recv() {
            self.handle(m, ctx);
            if self.quitting {
                return;
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.to_tray && self.tray.is_some() {
                self.panes.hidden = true;
                ctx.send_viewport_cmd(Cmd::CancelClose);
                ctx.send_viewport_cmd(Cmd::Visible(false));
            } else {
                self.shutdown();
                return;
            }
        }
        if let Some(a) = &self.auth {
            ctx.request_repaint_after(Duration::from_millis(200));
            if (a.host == "zvuk.com" || a.host.is_empty() || !a.interactive)
                && a.since.elapsed() > Duration::from_secs(24)
            {
                self.auth = None;
                if self.retry_stream.take() == Some(self.stream) {
                    self.waiting = false;
                }
                self.error = "Время входа истекло. Повторите попытку.".into();
            } else if a.interactive {
                a.bounds(ctx);
            }
        }
        if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::WindowFocused(true)))
        }) {
            self.motion = motion_allowed()
        }
        self.check_animations(ctx);
        let mix = &mut self.panes.mix;
        if self.player.active || !self.settings || self.preferences_tab != 0 || !mix.enabled {
            mix.demo = false
        }
        let demo = mix.demo && !self.panes.hidden;
        mix.playback(std::time::Instant::now(), self.player.active || demo);
        if demo {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        self.player.enabled.store(
            self.motion
                && (self.panes.full || ctx.screen_rect().width() >= 700.)
                && !self.settings
                && self.panes.spectrum
                && self.player.active
                && !ctx.input(|i| i.viewport().minimized.unwrap_or(false))
                && !self.panes.hidden,
            std::sync::atomic::Ordering::Relaxed,
        );
        {
            self.taskbar.update(frame, &self.bus, self.player.active);
            self.popup.show(ctx, &self.bus, self.player.active);
        }
        if !self.panes.hidden {
            self.draw(ctx, frame);
        }
        if !self.panes.hidden
            && self.texture_strength != 0
            && !ctx.input(|i| i.viewport().minimized.unwrap_or(false))
        {
            self.finish.paint(ctx, self.texture_strength);
        }
        self.taskbar.set_hidden(&self.bus, self.panes.hidden);
    }
}
fn main() -> eframe::Result {
    let instance = match instance::Instance::acquire() {
        Ok(Some(owner)) => owner,
        Ok(None) => return Ok(()),
        Err(err) => return Err(eframe::Error::AppCreation(Box::new(err))),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("Звук · ", env!("CARGO_PKG_VERSION")))
            .with_inner_size([1360., 930.])
            .with_min_inner_size([480., 550.])
            .with_icon(egui::IconData {
                rgba: tray_art::rgba(0),
                width: 32,
                height: 32,
            }),
        ..Default::default()
    };
    eframe::run_native(
        "Zvuk Polaris",
        options,
        Box::new(move |cc| {
            let app = App::new(&cc.egui_ctx);
            instance.listen(app.bus.clone());
            Ok(Box::new(app))
        }),
    )
}

use super::*;
#[path = "transfer_ui.rs"]
mod transfer_ui;
pub(crate) use transfer_ui::{Transfer, TransferEvent};
#[path = "artists.rs"]
mod artists;
#[path = "lettering.rs"]
mod lettering;
#[path = "preferences.rs"]
mod preferences;
#[path = "wave_view.rs"]
mod wave_view;
use egui::{
    Align2, Color32 as C, Context, FontFamily, FontId, Pos2, Rect, Sense, TextureHandle, Ui, pos2,
    vec2,
};

const BASE: C = C::from_rgb(5, 5, 6);
const PANEL: C = C::from_gray(17);
const DIM: C = C::from_gray(160);
const FG: C = C::from_rgb(244, 244, 247);
const LEFT: Align2 = Align2::LEFT_CENTER;
const MID: Align2 = Align2::CENTER_CENTER;
const RIGHT: Align2 = Align2::RIGHT_CENTER;
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn square(c: Pos2, s: f32) -> Rect {
    Rect::from_center_size(c, vec2(s, s))
}
fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
fn text(ui: &Ui, p: Pos2, a: Align2, s: &str, size: f32, c: C) {
    ui.painter().text(p, a, s, font(size), c);
}
fn label(ui: &Ui, r: Rect, s: &str, size: f32, c: C) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), font(size), c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width().max(1.));
    let g = ui.fonts(|f| f.layout_job(job));
    ui.painter()
        .galley(r.left_center() - vec2(0., g.size().y / 2.), g, c);
}
fn hit(ui: &mut Ui, r: Rect) -> egui::Response {
    let id = ui.id().with((
        "hit",
        r.left().to_bits(),
        r.top().to_bits(),
        r.width().to_bits(),
    ));
    ui.interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn fill(ui: &Ui, r: Rect, c: C) {
    ui.painter().rect_filled(r, 0., c);
}
fn outline(ui: &Ui, r: Rect, c: C) {
    for y in [r.top(), r.bottom()] {
        strip(ui, r.left(), y, r.width(), c, false);
    }
    for x in [r.left(), r.right()] {
        vertical(ui, x, r.top(), r.height(), c);
    }
}
fn strip(ui: &Ui, x: f32, y: f32, width: f32, c: C, thick: bool) {
    if width <= 0. {
        return;
    }
    let size = if thick { 10. } else { 8. };
    let symbol = if thick { "⠶" } else { "⠒" };
    let f = font(size);
    let cw = ui.fonts(|fonts| fonts.glyph_width(&f, '⣿'));
    let d = ui.ctx().pixels_per_point();
    let pitch = (cw * d).round().max(1.) / d;
    let pattern = symbol.repeat((width / pitch).ceil() as usize + 1);
    let clip = rect(x, y - size, width, 2. * size);
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .text(pos2(x, y + size * 0.1), LEFT, pattern, f, c);
}
fn vertical(ui: &Ui, x: f32, y: f32, height: f32, c: C) {
    let brush = ui
        .painter()
        .with_clip_rect(rect(x - 3., y, 6., height).intersect(ui.clip_rect()));
    for i in 0..(height / 10.).ceil() as usize {
        brush.text(
            pos2(x + 1., y + 5. + 10. * i as f32),
            MID,
            "⡇",
            font(10.),
            c,
        );
    }
}
fn line(ui: &Ui, x: f32, y: f32, w: f32) {
    strip(ui, x, y, w, palette::line(), false);
}
fn clock(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}
fn texture(ctx: &Context, key: &str, data: &[u8]) -> TextureHandle {
    let img = image::load_from_memory(data)
        .expect("embedded artwork")
        .to_rgba8();
    ctx.load_texture(
        key,
        egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            &img,
        ),
        egui::TextureOptions::LINEAR,
    )
}
pub struct Art {
    icons: TextureHandle,
    designs: Vec<TextureHandle>,
    thumbnails: HashMap<u8, TextureHandle>,
    grid: artwork::Grid,
    gif_preview: Option<Box<artwork::Grid>>,
    dust: Vec<(Pos2, f64)>,
    last: Pos2,
}
impl Art {
    pub(crate) fn invalidate_imports(&mut self) {
        self.thumbnails.retain(|id, _| *id < custom::FIRST);
    }
    pub fn new(ctx: &Context) -> Self {
        let mut f = egui::FontDefinitions::default();
        f.font_data.insert(
            "dejavu".into(),
            Arc::new(egui::FontData::from_static(include_bytes!(
                "../assets/DejaVuSans.ttf"
            ))),
        );
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            f.families
                .entry(family)
                .or_default()
                .insert(0, "dejavu".into());
        }
        ctx.set_fonts(f);
        let designs = (0..tray_art::NAMES.len())
            .map(|i| {
                ctx.load_texture(
                    format!("tray-{i}"),
                    egui::ColorImage::from_rgba_unmultiplied([32, 32], &tray_art::rgba(i)),
                    egui::TextureOptions::LINEAR,
                )
            })
            .collect();

        Self {
            designs,
            thumbnails: Default::default(),
            icons: texture(ctx, "icons", include_bytes!("../assets/symbols.png")),
            grid: artwork::Grid::default(),
            gif_preview: None,
            dust: vec![],
            last: Pos2::ZERO,
        }
    }
    fn icon(&self, ui: &Ui, i: usize, p: Pos2, size: f32, c: C) {
        ui.painter().image(
            self.icons.id(),
            square(p, size),
            rect((i % 8) as f32 / 8., (i / 8) as f32 / 4., 0.125, 0.25),
            c,
        );
    }
    fn button(&self, ui: &mut Ui, i: usize, p: Pos2, title: &str, color: C) -> bool {
        self.button_response(ui, i, p, title, color).clicked()
    }
    fn button_response(
        &self,
        ui: &mut Ui,
        i: usize,
        p: Pos2,
        title: &str,
        color: C,
    ) -> egui::Response {
        let r = square(p, 34.);
        let resp = hit(ui, r).on_hover_text(title);
        semantic(&resp, title);
        if resp.hovered() {
            fill(ui, r, palette::hover());
        }
        self.icon(
            ui,
            i,
            p,
            21.,
            if resp.hovered() {
                palette::accent()
            } else {
                color
            },
        );
        resp
    }
    fn pill(&self, ui: &mut Ui, r: Rect, i: usize, title: &str, primary: bool) -> bool {
        let resp = hit(ui, r);
        semantic(&resp, title);
        let c = if primary { BASE } else { FG };
        fill(
            ui,
            r,
            match (primary, resp.hovered()) {
                (true, true) => FG,
                (true, false) => palette::accent(),
                (false, true) => palette::hover(),
                _ => C::TRANSPARENT,
            },
        );

        self.icon(ui, i, r.left_center() + vec2(23., 0.), 18., c);
        text(ui, r.center() + vec2(12., 0.), MID, title, 14., c);
        resp.clicked()
    }
    fn particles(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if let Some(p) = ctx.pointer_hover_pos()
            && p.distance(self.last) > 6.
        {
            self.dust.push((p, now));
            self.last = p;
        }
        self.dust.retain(|(_, t)| now - t < 0.44);
        if self.dust.is_empty() {
            return;
        }
        let brush = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("spark"),
        ));
        for (p, t) in &self.dust {
            let age = ((now - t) / 0.44) as f32;
            let n = (t * 80.) as usize;
            brush.text(
                *p + vec2(-4., -age * 20.),
                MID,
                ["·", "+", "*", "·"][n % 4],
                font(13.),
                palette::accent().gamma_multiply(1. - age),
            );
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn semantic(resp: &egui::Response, name: &str) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if resp.has_focus() {
        resp.ctx.layer_painter(resp.layer_id).rect_stroke(
            resp.rect,
            0.,
            (2., palette::focus()),
            egui::StrokeKind::Inside,
        );
    }
}
fn star(ui: &Ui, p: Pos2, r: f32) {
    let paint = ui.painter();
    for i in 0..4 {
        let d = vec2((i as f32 * 1.5707964).cos(), (i as f32 * 1.5707964).sin());
        paint.add(egui::Shape::convex_polygon(
            vec![
                p + d * r,
                p + d.rot90() * r * 0.17,
                p - d.rot90() * r * 0.17,
            ],
            palette::accent(),
            egui::Stroke::NONE,
        ));
    }
}
fn section(ui: &Ui, r: Rect, name: &str) {
    let y = r.top();
    let x = r.left();
    let len = name.chars().count() as f32 * 7.25 + 16.;
    line(ui, x, y, 18.);
    line(ui, x + 18. + len, y, (r.width() - 18. - len).max(0.));
    text(ui, pos2(x + 26., y), LEFT, name, 12., palette::accent());
}
fn tab(ui: &mut Ui, r: Rect, name: &str, on: bool) -> bool {
    let resp = hit(ui, r);
    if resp.hovered() {
        fill(ui, r, palette::hover());
    }
    if on {
        strip(
            ui,
            r.left(),
            r.bottom(),
            r.width(),
            palette::accent(),
            false,
        );
    }
    semantic(&resp, name);
    text(
        ui,
        r.center(),
        MID,
        name,
        14.,
        if on {
            palette::accent()
        } else if resp.hovered() {
            FG
        } else {
            DIM
        },
    );
    resp.clicked()
}
impl App {
    fn menu(&mut self, ui: &mut Ui, r: Rect) {
        let body = rect(r.left(), r.top() + 22., r.width() - 22., r.height() - 26.);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            egui::ScrollArea::vertical()
                .id_salt("library")
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    let mut entries = vec![
                        (Page::Home, 0, "Главная".into()),
                        (Page::Favorites, 4, "Любимое".into()),
                        (Page::Playlists, 5, "Плейлисты".into()),
                        (Page::Albums, 26, "Альбомы".into()),
                        (Page::Artists, 10, "Артисты".into()),
                        (Page::Recent, 3, "История".into()),
                        (Page::Mix, 17, "Мой поток".into()),
                        (Page::Picks, 1, "Подборки".into()),
                    ];
                    for name in self.panes.lists.keys() {
                        entries.push((Page::Local(name.clone()), 2, name.clone()))
                    }
                    for (n, (page, id, name)) in entries.into_iter().enumerate() {
                        if n == 8 || n == 6 {
                            ui.add_space(12.)
                        }
                        let (row, resp) =
                            ui.allocate_exact_size(vec2(body.width(), 37.), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let active = page == self.page;
                        if active || resp.hovered() {
                            fill(ui, row, palette::hover())
                        }
                        if active {
                            vertical(
                                ui,
                                row.left() + 1.,
                                row.top(),
                                row.height(),
                                palette::accent(),
                            );
                        }
                        semantic(&resp, &name);
                        let c = if active { palette::accent() } else { FG };
                        self.art.icon(
                            ui,
                            id,
                            row.left_center() + vec2(21., 0.),
                            18.,
                            if active { palette::accent() } else { DIM },
                        );
                        label(
                            ui,
                            rect(row.left() + 43., row.top(), row.width() - 46., row.height()),
                            &name,
                            14.,
                            c,
                        );
                        if resp.clicked() {
                            self.open(page)
                        }
                    }
                    ui.add_space(14.);
                    for (id, name) in [(28, "Новый список"), (25, "Добавить аудио")]
                    {
                        let (r, resp) =
                            ui.allocate_exact_size(vec2(body.width(), 37.), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        semantic(&resp, name);
                        let ink = if resp.hovered() {
                            palette::accent()
                        } else {
                            DIM
                        };
                        self.art
                            .icon(ui, id, r.left_center() + vec2(21., 0.), 18., ink);
                        text(ui, r.left_center() + vec2(43., 0.), LEFT, name, 14., ink);
                        if resp.clicked() {
                            if id == 28 {
                                self.panes.edit = Some(Default::default())
                            } else {
                                self.bus.work(library::pick_files)
                            }
                        }
                    }
                });
        });
    }
    fn header(&mut self, ui: &mut Ui, r: Rect, frame: &eframe::Frame) {
        let wide = ui.ctx().screen_rect().width() >= 925.;
        let y = r.center().y;
        lettering::heading(
            ui,
            rect(r.left() + 6., y - 17., 110., 34.),
            "Звук",
            if wide { 3.8 } else { 3. },
            palette::accent(),
        );
        let x = r.left() + if wide { 215. } else { 92. };
        let library = !self.settings && !self.panes.full && self.page != Page::Queue;
        if tab(ui, rect(x, y - 18., 92., 36.), "Фонотека", library) {
            self.settings = false;
            self.panes.full = false;
            if self.page == Page::Queue {
                self.open(self.history.last().cloned().unwrap_or(Page::Home))
            }
        }
        if tab(
            ui,
            rect(x + 94., y - 18., 78., 36.),
            "Очередь",
            !self.settings && !self.panes.full && self.page == Page::Queue,
        ) {
            self.open(Page::Queue)
        }
        if tab(
            ui,
            rect(x + 174., y - 18., 68., 36.),
            "Плеер",
            !self.settings && self.panes.full,
        ) {
            self.settings = false;
            self.panes.full = true;
        }
        let right = r.right();
        if wide {
            let field = rect(x + 270., y - 18., (right - x - 473.).min(420.), 36.);
            ui.painter().rect_filled(field, 6., C::from_gray(19));
            self.art
                .icon(ui, 9, field.left_center() + vec2(19., 0.), 17., DIM);
            let input = ui.put(
                rect(
                    field.left() + 36.,
                    field.top() + 4.,
                    field.width() - 41.,
                    28.,
                ),
                egui::TextEdit::singleline(&mut self.query)
                    .font(font(14.))
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .hint_text("Треки и артисты")
                    .char_limit(180),
            );
            if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
                input.request_focus()
            }
            if field.width() > 240. && self.query.is_empty() && !input.has_focus() {
                text(
                    ui,
                    field.right_center() - vec2(14., 0.),
                    RIGHT,
                    "Ctrl K",
                    11.,
                    DIM,
                )
            }
            if input.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !self.query.trim().is_empty()
            {
                self.open(Page::Search(self.query.trim().into()))
            }
        }
        let account = rect(
            right - if wide { 178. } else { 80. },
            y - 18.,
            if wide { 128. } else { 36. },
            36.,
        );
        let resp = hit(ui, account);
        self.portrait(ui, account.left_center() + vec2(18., 0.), 30.);
        let sign_in = self.guest() && self.auth.is_none();
        let name = if self.auth.is_some() {
            "Вход…"
        } else if sign_in {
            "Войти"
        } else {
            self.profile_name()
        };
        semantic(
            &resp,
            if sign_in {
                "Войти"
            } else {
                "Профиль"
            },
        );
        if wide {
            label(
                ui,
                rect(account.left() + 46., y - 16., 82., 32.),
                name,
                14.,
                if resp.hovered() {
                    palette::accent()
                } else {
                    FG
                },
            )
        }
        if resp.on_hover_text(name).clicked() && self.auth.is_none() {
            if sign_in {
                self.login(frame, true)
            } else {
                self.preferences_tab = 2;
                self.settings = true
            }
        }
        if self.art.button(
            ui,
            if self.settings { 20 } else { 6 },
            pos2(right - 17., y),
            if self.settings {
                "Закрыть настройки"
            } else {
                "Настройки"
            },
            DIM,
        ) {
            self.settings = !self.settings;
            self.custom.to_top = true;
            self.preferences_tab = 0;
        }
        line(ui, r.left(), r.bottom() + 3., r.width());
    }
    fn list(&mut self, ui: &mut Ui, r: Rect, frame: &eframe::Frame) {
        let x = r.left() + 17.;
        let w = r.width() - 34.;
        let y = r.top() + 20.;
        if self.art.button(ui, 7, pos2(x + 8., y + 23.), "Назад", DIM)
            && let Some(p) = self.history.pop()
        {
            self.page = p;
            self.refresh()
        }
        let artist_page = matches!(self.page, Page::Artist(..));
        if artist_page {
            self.artist_heading(ui, rect(x + 34., y - 6., w - 151., 64.));
        } else {
            lettering::heading(
                ui,
                rect(x + 34., y - 2., w - 151., 48.),
                self.page.title(),
                3.4,
                FG,
            );
        }
        if self
            .art
            .button(ui, 9, pos2(x + w - 16., y + 23.), "Фильтр / Ctrl F", DIM)
        {
            self.panes.find = !self.panes.find;
            self.panes.scroll = self.panes.find;
            self.panes.filter.clear()
        }
        if self
            .art
            .button(ui, 24, pos2(x + w - 51., y + 23.), "Обновить", DIM)
        {
            if self.api.is_none() {
                self.login(frame, false)
            } else {
                self.refresh()
            }
        }
        let play_center = pos2(x + w - 94., y + 23.);
        let mut start = y + if artist_page { 72. } else { 52. };
        if !self.batch.artists.is_empty() {
            if let Some(target) = self.search_artists(ui, rect(x, start, w, 108.)) {
                self.open(target);
                return;
            }
            start += 118.;
        }
        if self.panes.find {
            let input = ui.put(
                rect(x, start, w, 31.),
                egui::TextEdit::singleline(&mut self.panes.filter)
                    .font(font(14.))
                    .hint_text("Фильтр по названию или артисту"),
            );
            if input.changed() {
                self.panes.focus = 0
            }
            if self.panes.scroll {
                input.request_focus();
                self.panes.scroll = false
            }
            start += 40.;
        }
        if self.page.private() && self.guest() {
            let c = r.center();
            self.art
                .icon(ui, 4, c - vec2(0., 68.), 34., palette::accent());
            text(
                ui,
                c - vec2(0., 21.),
                MID,
                "Войдите, чтобы открыть медиатеку",
                13.,
                FG,
            );
            if self.auth.is_none()
                && self.art.pill(
                    ui,
                    Rect::from_center_size(c + vec2(0., 35.), vec2(148., 42.)),
                    10,
                    "Войти",
                    true,
                )
            {
                self.login(frame, true)
            }
            return;
        }
        let ids = self.visible();
        if !ids.is_empty() {
            self.panes.focus = self.panes.focus.min(ids.len() - 1)
        }
        let y = start + 13.;
        let count = format!("{} {}", ids.len(), if self.batch.more { "+" } else { "" });
        text(ui, pos2(x + 9., y), LEFT, "#", 12., DIM);
        if let Some(&first) = ids.first()
            && self.batch.list[first].target.is_none()
        {
            let c = play_center;
            let play = hit(ui, square(c, 36.));
            let play_label = if self.shuffle {
                "Играть в случайном порядке"
            } else {
                "Играть список с начала"
            };
            semantic(&play, play_label);
            ui.painter().circle_filled(
                c,
                16.,
                if play.hovered() {
                    FG
                } else {
                    palette::accent()
                },
            );
            self.art.icon(ui, 11, c, 16., BASE);
            if play.on_hover_text(play_label).clicked() {
                self.panes.focus = 0;
                self.start_list(first);
            }
        }
        if tab(
            ui,
            rect(x + 32., y - 14., 104., 28.),
            if self.panes.sort {
                "А → Я"
            } else if matches!(self.page, Page::Search(_)) {
                "Треки"
            } else {
                "Название"
            },
            self.panes.sort,
        ) {
            self.panes.sort = !self.panes.sort;
            self.panes.focus = 0
        }
        text(ui, pos2(x + w - 4., y), RIGHT, &count, 12., DIM);
        if let Page::Local(name) = &self.page
            && self.art.button(
                ui,
                27,
                pos2(x + w - 69., y),
                "Изменить плейлист",
                palette::accent(),
            )
        {
            self.panes.edit = Some((name.clone(), name.clone(), false))
        }
        line(ui, x, y + 19., w);
        let body = rect(x - 6., y + 22., w + 12., (r.bottom() - y - 31.).max(60.));
        let mut row_toggle = false;
        let mut activate = None;
        let mut go = None;
        let mut like = None;
        let mut enqueue = None;
        let mut remove = None;
        let mut add = None;
        let keys = !self.panes.find
            && !ui.ctx().wants_keyboard_input()
            && !self.settings
            && self.panes.edit.is_none();
        if ui.input(|i| i.pointer.any_pressed()) {
            self.panes.keyboard_focus = false;
        }
        if keys && !ids.is_empty() {
            for (key, up) in [(egui::Key::ArrowUp, true), (egui::Key::ArrowDown, false)] {
                if ui.input(|i| i.key_pressed(key)) {
                    self.panes.keyboard_focus = true;
                    self.panes.focus = if up {
                        self.panes.focus.saturating_sub(1)
                    } else {
                        (self.panes.focus + 1).min(ids.len() - 1)
                    };
                    self.panes.scroll = true;
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                activate = Some(ids[self.panes.focus])
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            ui.spacing_mut().item_spacing.y = 0.;
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt(("tracks", self.serial))
                .auto_shrink([false, false]);
            if self.panes.scroll && !self.panes.find {
                scroll = scroll.vertical_scroll_offset(
                    (self.panes.focus as f32 * 56. - body.height() * 0.45).max(0.),
                );
                self.panes.scroll = false
            }
            scroll.show_rows(ui, 56., ids.len() + 1, |ui, range| {
                for n in range {
                    if n == ids.len() {
                        let (rr, _) = ui.allocate_exact_size(vec2(w, 56.), Sense::hover());
                        if self.loading || self.auth.is_some() {
                            text(ui, rr.center(), MID, "Загрузка…", 13., DIM)
                        } else if self.batch.more {
                            if self.art.pill(
                                ui,
                                Rect::from_center_size(rr.center(), vec2(170., 36.)),
                                28,
                                "Показать ещё",
                                false,
                            ) {
                                self.load()
                            }
                        } else if ids.is_empty() {
                            text(ui, rr.center(), MID, "Список пуст", 14., DIM)
                        }
                        continue;
                    }
                    let i = ids[n];
                    if self.batch.list[i].deferred {
                        let (rr, _) = ui.allocate_exact_size(vec2(w, 56.), Sense::hover());
                        text(ui, rr.center(), MID, "Загрузка…", 13., DIM);
                        if self.panes.resolving.is_empty() && self.error.is_empty() {
                            self.resolve_queue(i);
                        }
                        continue;
                    }
                    let t = &self.batch.list[i];
                    let (row, _) = ui.allocate_exact_size(vec2(w, 56.), Sense::hover());
                    let row = row.shrink2(vec2(1., 1.));
                    let y = row.center().y;
                    // Paging the favorites list assigns new row IDs even when
                    // playback already fetched that song into the queue.
                    let current = self.queue.get(self.pos).is_some_and(|q| {
                        q.entry == t.entry || (self.page == Page::Favorites && q.id == t.id)
                    });
                    let playing = current && self.panes.playing.is_some();
                    let focused = n == self.panes.focus;
                    let lead = if t.target.is_none() { 43. } else { 0. };
                    let play = if lead > 0. {
                        Some(hit(ui, rect(row.left(), row.top(), lead, row.height())))
                    } else {
                        None
                    };
                    let main = hit(
                        ui,
                        rect(
                            row.left() + lead,
                            row.top(),
                            row.width() - 91. - lead,
                            row.height(),
                        ),
                    );
                    let hovered = main.hovered() || play.as_ref().is_some_and(|p| p.hovered());
                    if let Some(button) = play {
                        let action = if playing && self.player.active {
                            "Пауза"
                        } else {
                            "Играть"
                        };
                        semantic(&button, action);
                        if button.clicked() && !button.double_clicked() {
                            self.panes.focus = n;
                            if playing {
                                row_toggle = true
                            } else if !(self.waiting && current) {
                                activate = Some(i)
                            }
                        }
                    }
                    if hovered || playing {
                        fill(ui, row, if playing { palette::hover() } else { PANEL })
                    }
                    if focused && self.panes.keyboard_focus {
                        ui.painter().rect_stroke(
                            row,
                            0.,
                            (2., palette::focus()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    semantic(
                        &main,
                        &format!(
                            "{} {} {}",
                            if playing {
                                "Сейчас играет"
                            } else {
                                ""
                            },
                            t.title,
                            t.artist
                        ),
                    );
                    if main.clicked() {
                        self.panes.focus = n;
                        if t.target.is_some() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            activate = Some(i)
                        }
                    }
                    if main.double_clicked() {
                        activate = Some(i)
                    }
                    let hover = if self.motion {
                        ui.ctx().animate_bool_with_time(main.id, hovered, 0.12)
                    } else {
                        1.
                    };
                    let number = pos2(row.left() + 22., y);
                    if self.waiting && current {
                        ui.put(
                            square(number, 18.),
                            egui::Spinner::new().color(palette::accent()),
                        );
                    } else if hovered && t.target.is_none() {
                        self.art.icon(
                            ui,
                            if playing && self.player.active {
                                12
                            } else {
                                11
                            },
                            number,
                            18.,
                            DIM.lerp_to_gamma(palette::accent(), hover),
                        )
                    } else if playing {
                        star(ui, number, 8.)
                    } else {
                        text(
                            ui,
                            number,
                            MID,
                            &format!("{:02}", n + 1),
                            12.,
                            DIM.lerp_to_gamma(FG, hover),
                        );
                    }
                    let left = row.left() + 43.;
                    label(
                        ui,
                        rect(left, y - 21., row.width() - 141., 22.),
                        &t.title,
                        14.,
                        if playing { palette::accent() } else { FG },
                    );
                    let byline = rect(left, y + 2., row.width() - 141., 19.);
                    let mut color = DIM;
                    if t.target.is_none()
                        && !t.artist_id.is_empty()
                        && !t.artist.is_empty()
                        && !matches!(&self.page,Page::Artist(id,_) if id == &t.artist_id)
                    {
                        let width = ui
                            .painter()
                            .layout_no_wrap(t.artist.clone(), font(12.), DIM)
                            .size()
                            .x;
                        let link = hit(ui, rect(left, y + 2., width.min(byline.width()), 19.));
                        semantic(&link, &format!("Открыть артиста {}", t.artist));
                        if link.hovered() {
                            color = palette::accent();
                        }
                        if link.on_hover_text("Открыть основного артиста").clicked()
                        {
                            go = Some(Page::Artist(t.artist_id.clone(), t.artist.clone()));
                        }
                    }
                    label(
                        ui,
                        byline,
                        if t.target.is_some() {
                            "Открыть"
                        } else {
                            &t.artist
                        },
                        12.,
                        color,
                    );
                    let right = row.right();
                    if t.target.is_none() {
                        let liked = self.liked.contains(&t.id);
                        if t.file.is_none()
                            && self.art.button(
                                ui,
                                4,
                                pos2(right - 76., y),
                                if liked {
                                    "Убрать из Любимого"
                                } else {
                                    "В Любимое"
                                },
                                if liked { palette::accent() } else { DIM },
                            )
                        {
                            like = Some(t.id.clone())
                        }
                        if main.hovered()
                            || row.contains(ui.ctx().pointer_hover_pos().unwrap_or_default())
                        {
                            if self.art.button(
                                ui,
                                25,
                                pos2(right - 30., y),
                                "Играть следующим",
                                palette::accent(),
                            ) {
                                enqueue = Some((i, true))
                            }
                        } else {
                            text(ui, pos2(right - 8., y), RIGHT, &clock(t.duration), 12., DIM)
                        }
                        main.context_menu(|ui| {
                            if ui.button("Слушать").clicked() {
                                activate = Some(i);
                                ui.close_menu()
                            }
                            for (title, next) in
                                [("Играть следующим", true), ("В конец очереди", false)]
                            {
                                if ui.button(title).clicked() {
                                    enqueue = Some((i, next));
                                    ui.close_menu()
                                }
                            }
                            if !t.album_id.is_empty() && ui.button("Альбом").clicked() {
                                go = Some(Page::Album(t.album_id.clone(), t.album.clone()));
                                ui.close_menu()
                            }
                            if !t.artist_id.is_empty() && ui.button("Артист").clicked() {
                                go = Some(Page::Artist(t.artist_id.clone(), t.artist.clone()));
                                ui.close_menu()
                            }
                            for name in self.panes.lists.keys() {
                                if ui.button(format!("+ {name}")).clicked() {
                                    add = Some((name.clone(), t.clone()));
                                    ui.close_menu()
                                }
                            }
                            if matches!(self.page, Page::Local(_))
                                && ui.button("Убрать из списка").clicked()
                            {
                                remove = Some(i);
                                ui.close_menu()
                            }
                        });
                    } else if self.art.button(ui, 8, pos2(right - 26., y), "Открыть", DIM) {
                        activate = Some(i)
                    }
                }
            });
        });
        if row_toggle {
            self.toggle()
        }
        if let Some(i) = activate {
            self.choose(i)
        }
        if let Some(p) = go {
            self.open(p)
        }
        if let Some(id) = like {
            self.heart(id)
        }
        if let Some((i, next)) = enqueue {
            let t = self.batch.list[i].clone();
            library::insert(&mut self.queue, t, next.then_some(self.pos));
            if self.page == Page::Queue {
                self.batch.list = self.queue.clone()
            }
        }
        if let Some((name, t)) = add
            && let Some(list) = self.panes.lists.get_mut(&name)
        {
            list.push(t);
            if self.page == Page::Local(name) {
                self.refresh()
            }
            self.save_settings()
        }
        if let Some(i) = remove
            && let Page::Local(name) = &self.page
            && let Some(list) = self.panes.lists.get_mut(name)
        {
            list.remove(i);
            self.save_settings();
            self.refresh()
        }
    }

    fn illustration(&mut self, ui: &Ui, image: Rect, preview: bool) -> u8 {
        if self.panes.mode == 2 {
            return 0;
        }
        let current = self.queue.get(self.pos);
        let pinned = self.panes.mix.enabled || self.panes.scene != 0;
        let mut picture = None;
        if let Some(t) = current
            && !pinned
            && !t.cover.is_empty()
        {
            picture = artists::request_image(&mut self.covers, &self.downloader, &t.cover);
        }

        let scene = if self.panes.mix.enabled {
            self.panes.mix.current
        } else if pinned {
            self.panes.scene
        } else if picture.is_some() {
            0
        } else {
            self.panes.last_scene
        };
        let (id, variant) = if scene > 0 {
            (
                "polaris",
                self.panes
                    .patterns
                    .get("polaris")
                    .copied()
                    .unwrap_or_default()
                    % 5,
            )
        } else {
            (current.map_or("", |t| t.cover.as_str()), 0)
        };
        self.art.grid.motion = if scene > 0 {
            self.panes.orbit_motion
        } else {
            self.panes.animation
        };
        let mix = &self.panes.mix;
        self.art.grid.transition_seconds = if mix.enabled || preview {
            mix.transition
        } else {
            0.
        };
        self.art.grid.speed = mix.speed;
        self.art.grid.mix_time =
            (mix.enabled && (self.player.active || mix.demo)).then_some(mix.animation_time);
        let scene = if scene >= custom::FIRST && !self.custom.clips.contains_key(&scene) {
            1
        } else {
            scene
        };
        self.art
            .grid
            .set_clip(self.custom.data(scene), self.custom.filter(scene));
        self.art.grid.scene = scene;
        self.art.grid.detail = self.panes.detail;
        self.art.grid.allowed = self.motion
            && !self.panes.hidden
            && !ui.input(|i| i.viewport().minimized.unwrap_or(false));
        self.art.grid.playing = self.player.active || preview;
        self.art
            .grid
            .draw(ui, image, id, self.panes.mode, variant, picture);
        scene
    }

    fn now(&mut self, ui: &mut Ui, r: Rect) {
        let center = r.center().x;
        let bottom = r.bottom();
        let spectrum = self.panes.spectrum && self.motion && self.player.active;
        let center_y = if self.panes.mode == 2 {
            r.center().y
        } else {
            bottom - if spectrum { 128. } else { 90. }
        };
        let image = rect(
            r.left() + 14.,
            r.top() + 12.,
            r.width() - 28.,
            (center_y - r.top() - 53.).max(10.),
        );
        self.illustration(ui, image, false);
        let current = self.queue.get(self.pos);
        let title = current.map(|t| t.title.as_str()).unwrap_or("Тишина");
        let by = current
            .map(|t| t.artist.as_str())
            .unwrap_or("Выберите трек");
        let name = ui.painter().layout_no_wrap(title.into(), font(25.), FG);
        if name.size().x < r.width() - 32. {
            ui.painter().galley(
                pos2(center - name.size().x / 2., center_y - name.size().y / 2.),
                name,
                FG,
            );
        } else {
            label(
                ui,
                rect(r.left() + 20., center_y - 19., r.width() - 40., 38.),
                title,
                23.,
                FG,
            )
        }
        let clip = ui.painter().with_clip_rect(r.shrink(8.));
        clip.text(pos2(center, center_y + 31.), MID, by, font(13.), DIM);
        if spectrum {
            let h = 11.;
            let cw = (r.width() / 34.).min(8.);
            for (j, v) in self.player.levels.iter().enumerate() {
                let q = (40. * v).round() as i32;
                for k in 0..5 {
                    let n = (q - 8 * k).clamp(0, 8);
                    if n > 0 {
                        clip.text(
                            pos2(center + (j as f32 - 15.5) * cw, bottom - 34. - k as f32 * h),
                            MID,
                            ['⠀', '⡀', '⣀', '⣄', '⣤', '⣦', '⣶', '⣷', '⣿'][n as usize],
                            font(12.),
                            palette::accent(),
                        );
                    }
                }
            }
        }
    }
    fn footer(&mut self, ui: &mut Ui, r: Rect) {
        line(ui, r.left(), r.top(), r.width());
        let width = r.width();
        let small = width < 750.;
        let x = r.left();
        let y = r.top();
        let mid = r.center().x;
        let item = self.queue.get(self.pos);
        let length = item.map_or(0., |t| t.duration as f32);
        let state = if self.waiting {
            "Загрузка…"
        } else if self.player.active {
            "Играет"
        } else if self.loaded {
            "Пауза"
        } else {
            "Остановлено"
        };
        let row = if small { y + 53. } else { y + 43. };
        let step = if small { 39. } else { 52. };
        if !small {
            let end = mid - step * 2. - 52.;
            label(
                ui,
                rect(x + 22., y + 21., end - x - 26., 23.),
                item.map(|t| t.title.as_str()).unwrap_or("Очередь пуста"),
                14.,
                FG,
            );
            label(
                ui,
                rect(x + 22., y + 47., end - x - 26., 17.),
                &format!(
                    "{state}  /  {} из {}",
                    if item.is_none() { 0 } else { self.pos + 1 },
                    self.queue.len()
                ),
                12.,
                DIM,
            );
        } else {
            text(ui, pos2(mid, y + 17.), MID, state, 11., DIM)
        }
        let active = self.player.active;
        let resp = hit(ui, square(pos2(mid, row), 40.));
        ui.painter().circle_filled(
            pos2(mid, row),
            19.,
            if resp.hovered() {
                FG
            } else {
                palette::accent()
            },
        );
        if self.waiting {
            ui.put(
                square(pos2(mid, row), 21.),
                egui::Spinner::new().color(BASE),
            );
        } else {
            self.art
                .icon(ui, if active { 12 } else { 11 }, pos2(mid, row), 20., BASE);
        }
        semantic(&resp, if active { "Пауза" } else { "Играть" });
        if resp.clicked() {
            self.toggle()
        }
        if self.art.button(ui, 13, pos2(mid - step, row), "Назад", FG) {
            self.skip(true)
        }
        if self.art.button(ui, 14, pos2(mid + step, row), "Далее", FG) {
            self.skip(false)
        }
        let shuffle_button = self.art.button_response(
            ui,
            17,
            pos2(mid - step * 2., row),
            &format!(
                "Перемешивание · {}\nПКМ — выбрать алгоритм",
                self.order.mode().name()
            ),
            if self.shuffle { palette::accent() } else { DIM },
        );
        if shuffle_button.clicked() {
            self.shuffle = !self.shuffle;
            self.order.reset();
        }
        shuffle_button.context_menu(|ui| {
            ui.label("Алгоритм перемешивания");
            for mode in shuffle::Mode::ALL {
                if ui
                    .selectable_label(self.order.mode() == mode, mode.name())
                    .on_hover_text(mode.description())
                    .clicked()
                {
                    if self.order.set_mode(mode) {
                        self.save_settings();
                    }
                    self.shuffle = true;
                    ui.close_menu();
                }
            }
        });
        if self.art.button(
            ui,
            18,
            pos2(mid + step * 2., row),
            "Повтор",
            if self.repeat > 0 {
                palette::accent()
            } else {
                DIM
            },
        ) {
            self.repeat = (self.repeat + 1) % 3
        }
        if self.repeat > 0 {
            text(
                ui,
                pos2(mid + step * 2. + 15., row - 12.),
                LEFT,
                if self.repeat == 1 { "1" } else { "все" },
                10.,
                palette::accent(),
            )
        }
        let bar = rect(x + 79., y + 77., width - 158., 19.);
        let position = self
            .panes
            .seek
            .filter(|(id, _)| *id == self.stream)
            .map_or(self.player.pos, |(_, v)| v);
        text(
            ui,
            bar.left_center() - vec2(12., 0.),
            RIGHT,
            &clock(position as u64),
            12.,
            FG,
        );
        text(
            ui,
            bar.right_center() + vec2(12., 0.),
            LEFT,
            if length > 0. {
                clock(length as u64)
            } else {
                "--:--".into()
            }
            .as_str(),
            12.,
            DIM,
        );
        if !self.loaded || self.panes.no_seek || length <= 0. {
            line(ui, bar.left(), bar.center().y, bar.width());
        } else if let Some(v) = slider(ui, bar, position / length, "Позиция") {
            self.panes.seek = Some((self.stream, v * length))
        }
        if ui.input(|i| i.pointer.any_released())
            && let Some((id, v)) = self.panes.seek.take()
            && id == self.stream
        {
            self.player.seek(id, v)
        }
        let size = if small { 54. } else { width.min(1200.) * 0.115 };
        let right = r.right() - 18.;
        if self.art.button(
            ui,
            if self.volume > 0. { 15 } else { 16 },
            pos2(right - size - 25., row),
            "Включить или выключить звук",
            DIM,
        ) {
            if self.volume > 0. {
                self.unmute = self.volume;
                self.volume = 0.
            } else {
                self.volume = self.unmute
            }
            self.player.volume(self.volume)
        }
        if let Some(v) = slider(
            ui,
            rect(right - size, row - 10., size, 20.),
            self.volume,
            "Громкость",
        ) {
            self.volume = v;
            self.player.volume(v)
        }
    }
    fn compact(&mut self, ui: &mut Ui, r: Rect, frame: &eframe::Frame) {
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.horizontal(|ui| {
                let mut selected = None;
                egui::ComboBox::from_id_salt("library")
                    .selected_text("Медиатека")
                    .show_ui(ui, |ui| {
                        for p in [
                            Page::Home,
                            Page::Favorites,
                            Page::Playlists,
                            Page::Albums,
                            Page::Artists,
                            Page::Recent,
                            Page::Mix,
                            Page::Picks,
                        ]
                        .into_iter()
                        .chain(self.panes.lists.keys().cloned().map(Page::Local))
                        {
                            if ui.selectable_label(p == self.page, p.title()).clicked() {
                                selected = Some(p);
                            }
                        }
                        if ui.button("+ Новый список").clicked() {
                            self.panes.edit = Some(Default::default())
                        }
                        if ui.button("+ Добавить аудио").clicked() {
                            self.bus.work(library::pick_files)
                        }
                    });
                if let Some(p) = selected {
                    self.open(p)
                }
                let input = ui.add_sized(
                    [r.width() - 225., 26.],
                    egui::TextEdit::singleline(&mut self.query).hint_text("Треки и артисты"),
                );
                if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
                    input.request_focus()
                }
                if input.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && !self.query.trim().is_empty()
                {
                    self.open(Page::Search(self.query.trim().into()))
                }
                if self.guest() && self.auth.is_none() && ui.button("Войти").clicked() {
                    self.login(frame, true)
                }
            });
        });
    }
    pub fn draw(&mut self, ctx: &Context, frame: &eframe::Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BASE))
            .show(ctx, |ui| {
                let size = ctx.screen_rect().size();
                let (w, h) = (size.x, size.y);
                if let Some(a) = &self.auth
                    && a.interactive
                {
                    text(ui, pos2(30., 32.), LEFT, "Вход в Звук", 21., FG);
                    text(ui, pos2(204., 32.), LEFT, &a.host, 14., palette::accent());
                    text(ui, pos2(w / 2., h / 2.), MID, "Авторизация…", 16., DIM);
                    if self
                        .art
                        .pill(ui, rect(w - 152., 12., 136., 40.), 20, "Отмена", false)
                    {
                        self.auth = None;
                    }
                    return;
                }
                let pad = (w * 0.03).min(55.);
                let mut top = 90.;
                let wide = w >= 925.;
                self.header(ui, rect(pad, 8., w - pad * 2., 61.), frame);
                if self.settings
                    && self.custom.editor.is_none()
                    && ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    self.settings = false;
                }
                if !(self.settings && self.preferences_tab == 4)
                    && let Some(open) = self.transfer.banner(ui, rect(pad, 78., w - pad * 2., 32.))
                {
                    if open {
                        self.settings = true;
                        self.preferences_tab = 4;
                    }
                    top += 32.;
                }
                if self.settings {
                    let bottom = h - 121.;
                    self.preferences_view(ui, rect(pad, top, w - pad * 2., bottom - top), frame);
                    self.footer(ui, rect(pad, bottom, w - pad * 2., 108.));
                    return;
                }
                if !wide && !self.panes.full {
                    self.compact(ui, rect(pad, top - 6., w - pad * 2., 32.), frame);
                    top += 34.;
                }
                if !self.error.is_empty() {
                    let needs_login =
                        self.guest() && matches!(self.error.as_str(), LOGIN_LISTEN | LOGIN_HEART);
                    let b = rect(pad, top - 5., w - 2. * pad, 37.);
                    fill(ui, b, C::from_rgb(50, 27, 34));
                    label(
                        ui,
                        rect(b.left() + 10., b.top(), b.width() - 150., 37.),
                        &self.error,
                        13.,
                        FG,
                    );
                    if tab(
                        ui,
                        rect(b.right() - 138., b.top() + 4., 93., 28.),
                        if needs_login {
                            "Войти"
                        } else {
                            "Повторить"
                        },
                        false,
                    ) {
                        if self.panes.device_error {
                            self.panes.resume = self.player.pos;
                            self.player = player::Player::new(self.bus.clone());
                            self.panes.device_error = false;
                            self.error.clear();
                            self.play(self.pos)
                        } else if needs_login {
                            self.login(frame, true)
                        } else if let Some(fresh) = self.radio.failed.take() {
                            self.request_wave(fresh)
                        } else if api::renew(&self.error)
                            || (!self.loaded
                                && self.queue.get(self.pos).is_some_and(|t| t.file.is_none()))
                        {
                            let retry = !self.loaded && !self.queue.is_empty();
                            self.login(frame, false);
                            if retry && self.auth.is_some() {
                                self.retry_stream = Some(self.stream);
                                self.waiting = true;
                            }
                        } else if !self.loaded && !self.queue.is_empty() {
                            self.play(self.pos)
                        } else if self.api.is_none() {
                            self.login(frame, false)
                        } else {
                            self.refresh()
                        }
                    }
                    if self
                        .art
                        .button(ui, 20, b.right_center() - vec2(18., 0.), "Закрыть", FG)
                    {
                        self.error.clear()
                    }
                    top += 50.;
                }
                if !self.settings && self.panes.edit.is_none() {
                    if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                        self.panes.full = false;
                        self.panes.find = true;
                        self.panes.scroll = true;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        if !self.panes.filter.is_empty() {
                            self.panes.filter.clear()
                        } else if self.panes.find {
                            self.panes.find = false
                        } else {
                            self.panes.full = false
                        }
                    }
                    if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Space))
                    {
                        self.toggle()
                    }
                }
                let bottom = h - 121.;
                let outer = rect(pad, top, w - pad * 2., bottom - top);

                let l = pad + if wide && !self.panes.full { 215. } else { 0. };
                let split = if self.panes.full {
                    l
                } else if w < 700. {
                    w - pad
                } else {
                    l + (w - pad - l) * 0.58
                };
                if wide && !self.panes.full {
                    self.menu(ui, rect(pad, top, 215., outer.height()))
                }
                if self.page == Page::Mix && !self.panes.full {
                    self.wave_screen(ui, rect(l, top, w - pad - l, outer.height()), frame);
                } else {
                    if !self.panes.full {
                        self.list(ui, rect(l, top, split - l, outer.height()), frame)
                    }
                    if self.panes.full || w >= 700. {
                        self.now(ui, rect(split, top, w - pad - split, outer.height()))
                    }
                }
                self.footer(ui, rect(pad, bottom, w - pad * 2., 108.));
            });
        self.gif_dialog(ctx);
        if let Some((old, mut name, mut deleting)) = self.panes.edit.take() {
            let mut open = true;
            let mut done = false;
            egui::Window::new("Локальный плейлист")
                .open(&mut open)
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    if deleting {
                        ui.label("Удалить плейлист? Аудиофайлы останутся на диске.");
                        if ui.button("Удалить список").clicked() {
                            self.panes.lists.remove(&old);
                            self.open(Page::Home);
                            done = true;
                        }
                        if ui.button("Отмена").clicked() {
                            deleting = false
                        }
                    } else {
                        ui.text_edit_singleline(&mut name);
                        let valid = !name.trim().is_empty()
                            && !self.panes.lists.contains_key(name.trim())
                            && name.trim() != "Свои файлы";
                        if ui
                            .add_enabled(valid, egui::Button::new("Сохранить"))
                            .clicked()
                        {
                            let items = self.panes.lists.remove(&old).unwrap_or_default();
                            let new = name.trim().to_owned();
                            self.panes.lists.insert(new.clone(), items);
                            self.open(Page::Local(new));
                            done = true;
                        }
                        if !old.is_empty() && ui.button("Удалить…").clicked() {
                            deleting = true
                        }
                    }
                });
            if done {
                self.save_settings()
            } else if open && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.panes.edit = Some((old, name, deleting))
            }
        }
        if self.effects && self.motion {
            self.art.particles(ctx)
        }
    }
}
fn slider(ui: &mut Ui, r: Rect, v: f32, name: &str) -> Option<f32> {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let response = ui
        .interact(r, id, Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::slider(true, v as f64, name));
    let y = r.center().y;
    let x = r.left() + v.clamp(0., 1.) * r.width();
    strip(ui, r.left(), y, r.width(), palette::line(), true);
    strip(ui, r.left(), y, x - r.left(), palette::accent(), true);
    star(ui, pos2(x, y), if response.hovered() { 9. } else { 6. });
    response
        .interact_pointer_pos()
        .map(|pos| ((pos.x - r.left()) / r.width()).clamp(0., 1.))
}

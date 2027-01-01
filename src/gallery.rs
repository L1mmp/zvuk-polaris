use super::*;
#[path = "import_ui.rs"]
mod import_ui;

fn tile(ui: &mut Ui, r: Rect, name: &str, on: bool) -> egui::Response {
    let resp = hit(ui, r);
    semantic(&resp, name);
    let bg = if on {
        palette::hover()
    } else if resp.hovered() {
        C::from_gray(31)
    } else {
        PANEL
    };
    ui.painter().rect_filled(r, 6., bg);
    if on || resp.hovered() {
        ui.painter().rect_stroke(
            r,
            6.,
            (
                1.,
                if on {
                    palette::accent()
                } else {
                    palette::line()
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

fn segment(r: Rect, i: usize, count: usize) -> Rect {
    let w = (r.width() + 6.) / count as f32;
    rect(r.left() + i as f32 * w, r.top(), w - 6., r.height())
}

fn density(ui: &Ui, r: Rect, i: usize, tilt: bool, c: C) {
    if tilt {
        let angle = -0.75 + i as f32 * 0.375;
        let rot = egui::emath::Rot2::from_angle(angle);
        let width = (r.width() * 0.32).min(18.);
        for k in 0..28 {
            let t = std::f32::consts::TAU * k as f32 / 28.;
            let delta = rot * vec2(width * t.cos(), 4.3 * t.sin());
            ui.painter().circle_filled(r.center() + delta, 1., c);
        }
        ui.painter().circle_filled(r.center(), 3.4, c);
    } else {
        let n = 2 + i;
        let pitch = (18. / (n as f32 - 0.7)).min(10.);
        let cols = (26. / pitch) as usize + 1;
        for j in 0..n {
            for k in 0..cols {
                let d = vec2(
                    k as f32 - (cols - 1) as f32 * 0.5,
                    j as f32 - (n - 1) as f32 * 0.5,
                );
                ui.painter()
                    .circle_filled(r.center() + d * pitch, (pitch * 0.32).min(2.35), c);
            }
        }
    }
}

fn dots_control(ui: &mut Ui, name: &str, value: &mut u8, tilt: bool) -> bool {
    let r = row(ui, 36.);
    text(ui, r.left_center(), LEFT, name, 13., DIM);
    let mut group = r;
    group.min.x += 90.;
    for i in 0..5 {
        let b = segment(group, i, 5);
        let on = i == *value as usize;
        let title = format!("{} · {} из 5", name, i + 1);
        let resp = tile(ui, b, &title, on);
        density(
            ui,
            b,
            i,
            tilt,
            if on || resp.hovered() {
                palette::accent()
            } else {
                DIM
            },
        );
        if resp.on_hover_text(title).clicked() {
            *value = i as u8;
            return true;
        }
    }
    false
}

fn effect_picker(ui: &mut Ui, name: &str, items: &[(u8, &str)], value: &mut u8) -> bool {
    let r = row(ui, 36.);
    text(ui, r.left_center(), LEFT, name, 13., DIM);
    let mut group = r;
    group.min.x += 90.;
    let mut changed = false;
    for (i, &(key, s)) in items.iter().enumerate() {
        let b = segment(group, i, items.len());
        let on = *value == key;
        let resp = tile(ui, b, s, on);
        text(
            ui,
            b.center(),
            MID,
            s,
            if b.width() < 85. { 12. } else { 13. },
            if on { palette::accent() } else { FG },
        );
        if resp.clicked() {
            *value = key;
            changed = true
        }
    }
    changed
}

impl App {
    fn speed_control(&mut self, ui: &mut Ui) -> bool {
        let area = row(ui, 28.);
        let mut speed = self.panes.mix.speed as f32;
        if range(ui, area, Slider::Speed, &mut speed) {
            self.panes.mix.speed = (f64::from(speed) * 10.).round() / 10.;
            return true;
        }
        false
    }

    pub(super) fn rendering_controls(&mut self, ui: &mut Ui) -> bool {
        let mut changed = effect_picker(
            ui,
            "Стиль",
            &[(1, "⣿  Брайль"), (0, "#  ASCII"), (2, "Aa  Текст")],
            &mut self.panes.mode,
        );
        if self.panes.mode == 2 {
            return changed;
        }
        ui.add_space(8.);
        changed |= dots_control(ui, "Плотность", &mut self.panes.detail, false);
        ui.add_space(8.);
        let active = if self.panes.mix.enabled {
            self.panes.mix.current
        } else {
            self.panes.scene
        };
        if !self.motion {
            caption(ui, "Анимация отключена в Windows");
        } else if active != 0 {
            changed |= effect_picker(
                ui,
                "Анимация",
                &[(0, "Выкл."), (1, "Движение"), (3, "Мышь")],
                &mut self.panes.orbit_motion,
            );
        } else if self.panes.mode == 1 {
            changed |= effect_picker(
                ui,
                "Анимация",
                &[(0, "Выкл."), (1, "Волна"), (2, "Вращение"), (3, "Мышь")],
                &mut self.panes.animation,
            );
        }
        if self.motion && (active != 0 || self.panes.mode == 1) {
            ui.add_space(6.);
            changed |= self.speed_control(ui);
        }
        if active == 1 {
            ui.add_space(8.);
            let mut tilt = (self
                .panes
                .patterns
                .get("polaris")
                .copied()
                .unwrap_or_default()
                % 5) as u8;
            if dots_control(ui, "Наклон", &mut tilt, true) {
                self.panes
                    .patterns
                    .insert("polaris".into(), u32::from(tilt));
                changed = true;
            }
        }
        changed
    }

    fn mix_bar(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let mix = &mut self.panes.mix;
        let mut changed = false;
        let count = mix.selected.len();
        let all = artwork::NAMES.len() - 1 + self.custom.clips.len();
        text(
            ui,
            area.left_center(),
            LEFT,
            &format!("Выбрано  {count} / {all}"),
            13.,
            palette::accent(),
        );
        let bulk = rect(area.left() + 123., area.center().y - 14., 104., 28.);
        let action = if count == all {
            "Оставить одну"
        } else {
            "Выбрать все"
        };
        let resp = hit(ui, bulk);
        semantic(&resp, action);
        text(
            ui,
            bulk.center(),
            MID,
            action,
            13.,
            if resp.hovered() { FG } else { DIM },
        );
        if resp.clicked() {
            mix.selected = if count == all {
                vec![mix.current]
            } else {
                (1..artwork::NAMES.len() as u8)
                    .chain(self.custom.clips.keys().copied())
                    .collect()
            };
            mix.restart();
            changed = true;
        }
        let order = rect(area.right() - 144., area.center().y - 15., 144., 30.);
        let name = if mix.ordered {
            "По порядку"
        } else {
            "Вразброс"
        };
        let resp = tile(ui, order, name, false);
        self.art.icon(
            ui,
            if mix.ordered { 18 } else { 17 },
            order.left_center() + vec2(20., 0.),
            16.,
            palette::accent(),
        );
        text(ui, order.center() + vec2(9., 0.), MID, name, 13., FG);
        if resp.on_hover_text("Изменить порядок показа").clicked() {
            mix.ordered = !mix.ordered;
            mix.restart();
            changed = true;
        }
        changed
    }

    fn card(&mut self, ui: &mut Ui, r: Rect, id: u8) -> bool {
        let name = self.custom.name(id);
        let mix = &self.panes.mix;
        let on = if mix.enabled {
            mix.selected.contains(&id)
        } else {
            self.panes.last_scene == id
        };
        let resp = tile(ui, r, name, on);
        let ink = if on {
            palette::accent()
        } else if resp.hovered() {
            FG
        } else {
            C::from_gray(205)
        };
        if ui.is_rect_visible(r) {
            let texture = self.art.thumbnails.entry(id).or_insert_with(|| {
                ui.ctx().load_texture(
                    format!("scene-{id}"),
                    artwork::thumbnail(id, self.custom.data(id), self.custom.filter(id)),
                    egui::TextureOptions::LINEAR,
                )
            });
            let h = (r.height() - 28.).min((r.width() - 10.) * 0.6);
            ui.painter().image(
                texture.id(),
                Rect::from_center_size(
                    pos2(r.center().x, r.top() + h * 0.5 + 4.),
                    vec2(h / 0.6, h),
                ),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                if id >= crate::custom::FIRST {
                    C::WHITE
                } else {
                    ink
                },
            );
            let short = match id {
                7 => "Мотылёк",
                8 => "Костёр",
                10 => "Мёбиус",
                12 => "Клейн",
                13 => "Тор",
                15 => "Фибоначчи",
                16 => "Лиссажу",
                18 => "Лоренц",
                19 => "Волны",
                _ => name,
            };
            let width = ui
                .painter()
                .layout_no_wrap(name.into(), font(12.), FG)
                .size()
                .x;
            let canvas = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            canvas.text(
                r.center_bottom() - vec2(0., 13.),
                MID,
                if width > r.width() - 9. { short } else { name },
                font(12.),
                if on { ink } else { FG },
            );
            if on {
                let center = r.right_top() + vec2(-11., 11.);
                ui.painter().circle_filled(center, 7., palette::accent());
                let path = [vec2(-3.3, 0.), vec2(-0.7, 2.4), vec2(3.3, -2.4)].map(|d| center + d);
                ui.painter().line_segment([path[0], path[1]], (1.6, BASE));
                ui.painter().line_segment([path[1], path[2]], (1.6, BASE));
            }
        }
        let last = mix.enabled && on && mix.selected.len() == 1;
        let tip = if last {
            "Добавьте ещё одну сцену, чтобы убрать эту"
        } else {
            name
        };
        resp.on_hover_text(tip).clicked() && !last
    }

    pub(super) fn gallery(&mut self, ui: &mut Ui, compact: bool) -> bool {
        let mut changed = false;
        let mut source = if self.panes.mix.enabled {
            2
        } else {
            usize::from(self.panes.scene != 0)
        };
        let mut top = row(ui, 42.);
        if compact {
            let tune = rect(top.right() - 42., top.top(), 42., 42.);
            top.max.x -= 48.;
            if tile(ui, tune, "Настроить заставку", self.panes.tune)
                .on_hover_text("Стиль и смена заставок")
                .clicked()
            {
                self.panes.tune = !self.panes.tune;
            }
            self.art.icon(ui, 6, tune.center(), 19., palette::accent());
        }
        for (i, (icon, label)) in [(26, "Обложка"), (1, "Сцена"), (17, "Микс")]
            .into_iter()
            .enumerate()
        {
            let b = segment(top, i, 3);
            let resp = tile(ui, b, label, source == i);
            let ink = if source == i { palette::accent() } else { FG };
            let w = ui
                .painter()
                .layout_no_wrap(label.into(), font(14.), ink)
                .size()
                .x;
            self.art
                .icon(ui, icon, b.center() - vec2(w * 0.5 + 5., 0.), 17., ink);
            text(ui, b.center() + vec2(12., 0.), MID, label, 14., ink);
            if resp.clicked() {
                source = i;
                self.panes.mix.enabled = i == 2;
                self.panes.mix.restart();
                self.panes.mix.demo = false;
                if i != 2 {
                    self.panes.scene = if i == 0 { 0 } else { self.panes.last_scene };
                }
                if self.panes.mode == 2 {
                    self.panes.mode = 1;
                }
                self.panes.tune = false;
                changed = true;
            }
        }
        if compact && self.panes.tune {
            ui.add_space(12.);
            if source == 2 {
                let nav = row(ui, 36.);
                let name = self.custom.name(self.panes.mix.current).to_owned();
                changed |= self.mix_navigation(ui, nav, &name);
                ui.add_space(8.);
                changed |= self.mix_controls(ui);
                ui.add_space(18.);
            }
            changed |= self.rendering_controls(ui);
            return changed;
        }
        let area = row(ui, 48.);
        if source == 2 {
            changed |= self.mix_bar(ui, area);
        } else {
            text(
                ui,
                area.left_center(),
                LEFT,
                if source == 0 {
                    "Если у трека нет обложки"
                } else {
                    "Одна сцена для всех треков"
                },
                13.,
                DIM,
            );
        }
        let cols = if ui.available_width() >= 484. { 4 } else { 3 };
        let count = artwork::NAMES.len() - 1;
        let h = if cols == 4 {
            (ui.available_height() / count.div_ceil(cols) as f32).clamp(80., 96.)
        } else {
            91.
        };
        let mut line = Rect::NOTHING;
        let custom: Vec<_> = self.custom.clips.keys().copied().collect();
        for group in [(1..=count as u8).collect::<Vec<_>>(), custom] {
            let count = group.len();
            for (i, &scene) in group.iter().enumerate() {
                if i % cols == 0 {
                    line = row(ui, h + if scene >= custom::FIRST { 34. } else { 0. });
                }
                let width = cols.min(count - (i / cols) * cols);
                let mut r = segment(line, i % cols, width);
                r.max.y -= 6.;
                if scene >= custom::FIRST {
                    r.max.y -= 34.;
                    let actions = rect(r.left(), r.bottom() + 3., r.width(), 29.);
                    import_ui::gif_actions(self, ui, actions, scene);
                }
                if self.card(ui, r, scene) {
                    if source == 2 {
                        self.panes.mix.select(scene);
                    } else {
                        self.panes.last_scene = scene;
                        if source == 1 {
                            self.panes.scene = scene;
                        }
                    }
                    if self.panes.mode == 2 {
                        self.panes.mode = 1;
                    }
                    changed = true;
                }
            }
            if group.first() == Some(&1) {
                changed |= import_ui::controls(self, ui);
                ui.add_space(8.);
            }
        }
        changed
    }
    fn mix_controls(&mut self, ui: &mut Ui) -> bool {
        use scene_mix::Change;
        let mix = &mut self.panes.mix;
        let mut changed = false;
        let mut mode = match mix.change {
            Change::Track => 0,
            Change::Timer => 1,
            Change::Cycle => 2,
        };
        if effect_picker(
            ui,
            "Смена",
            &[(0, "Трек"), (1, "Таймер"), (2, "Цикл")],
            &mut mode,
        ) {
            mix.change = [Change::Track, Change::Timer, Change::Cycle][mode as usize];
            mix.demo = false;
            mix.restart();
            changed = true;
        }
        let area = row(ui, 42.);
        match mix.change {
            Change::Timer => {
                let mut value = mix.seconds as f32;
                if range(ui, area, Slider::Timer, &mut value) {
                    mix.seconds = value as u64;
                    changed = true;
                }
            }
            Change::Track => text(
                ui,
                area.left_center(),
                LEFT,
                "Новая заставка с каждым треком",
                13.,
                DIM,
            ),
            Change::Cycle => text(
                ui,
                area.left_center(),
                LEFT,
                &format!(
                    "Один проход основного движения  ·  {:.1} с",
                    mix.period() / mix.speed
                ),
                13.,
                DIM,
            ),
        }
        let area = row(ui, 36.);
        changed |= range(ui, area, Slider::Transition, &mut mix.transition);
        changed
    }

    fn mix_navigation(&mut self, ui: &mut Ui, nav: Rect, name: &str) -> bool {
        let w = nav.width();
        let mut changed = false;
        let mix = &mut self.panes.mix;
        let single = mix.selected.len() < 2;
        let p = nav.left_center() + vec2(16., 0.);
        let accent = palette::accent();
        ui.painter().circle_stroke(p, 14., (1.5, palette::line()));
        let theta = mix.progress() * std::f32::consts::TAU;
        if theta > 0.001 {
            let path = (0..=48)
                .map(|i| {
                    let a = i as f32 / 48. * theta;
                    p + vec2(a.sin(), -a.cos()) * 14.
                })
                .collect();
            ui.painter().add(egui::Shape::line(path, (2., accent)));
        }
        self.art.icon(ui, 17, p, 15., accent);
        let title = if single {
            "Добавьте ещё одну сцену"
        } else {
            name
        };
        label(
            ui,
            rect(nav.left() + 40., nav.top(), w - 120., 38.),
            title,
            14.,
            FG,
        );
        if !single {
            if mix.change != scene_mix::Change::Track
                && !self.player.active
                && self.art.button(
                    ui,
                    if mix.demo { 12 } else { 11 },
                    nav.right_center() - vec2(57., 0.),
                    if mix.demo {
                        "Остановить показ"
                    } else {
                        "Запустить показ без музыки"
                    },
                    accent,
                )
            {
                mix.demo = !mix.demo;
            }
            if self.art.button(
                ui,
                14,
                nav.right_center() - vec2(17., 0.),
                "Следующая заставка",
                accent,
            ) {
                mix.next();
                changed = true;
            }
        }

        changed
    }
    pub(super) fn stage(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let mut changed = false;
        let mixed = self.panes.mix.enabled;
        let w = (r.width() - 16.).min(510.);
        let x = r.center().x - w * 0.5;
        let height = if mixed && !self.panes.tune {
            184.
        } else {
            let planet = if mixed {
                self.panes.mix.current
            } else {
                self.panes.scene
            } == 1;
            158. + if mixed { 42. } else { 0. } + if planet { 44. } else { 0. }
        };
        let panel = rect(x, r.bottom() - height - 6., w, height);
        let nav = rect(x, panel.top() - 56., w, 38.);
        let canvas = rect(
            r.left() + 6.,
            r.top() + 6.,
            r.width() - 12.,
            nav.top() - r.top() - 14.,
        );
        let scene = if self.panes.mode != 2 {
            self.illustration(ui, canvas, true)
        } else {
            let item = self.queue.get(self.pos);
            let name = item.map_or("Тишина", |t| t.title.as_str());
            ui.painter()
                .with_clip_rect(canvas)
                .text(canvas.center(), MID, name, font(24.), FG);
            self.panes.last_scene
        };
        let name = if self.panes.mode == 2 {
            "Только текст"
        } else {
            self.custom.name(scene)
        }
        .to_owned();
        if mixed {
            changed |= self.mix_navigation(ui, nav, &name);
        } else {
            text(ui, nav.center(), MID, &name, 15., palette::accent());
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            if mixed {
                let t = row(ui, 32.);
                for (i, s) in ["Микс", "Вид и движение"].into_iter().enumerate() {
                    if tab(ui, segment(t, i, 2), s, self.panes.tune == (i == 1)) {
                        self.panes.tune = i == 1;
                    }
                }
                ui.add_space(10.);
            }
            if !mixed || self.panes.tune {
                changed |= self.rendering_controls(ui);
            } else {
                changed |= self.mix_controls(ui);
                if self.motion && self.panes.mode != 2 {
                    changed |= self.speed_control(ui);
                }
            }
        });
        changed
    }
}

enum Slider {
    Timer,
    Transition,
    Speed,
}
fn range(ui: &mut Ui, r: Rect, kind: Slider, v: &mut f32) -> bool {
    let (name, min, max, step) = match kind {
        Slider::Timer => ("Интервал", 3., 120., 1.),
        Slider::Transition => ("Сборка точек", 0., 2.5, 0.1),
        Slider::Speed => ("Скорость", 0.1, 1., 0.1),
    };
    text(ui, r.left_center(), LEFT, name, 13., DIM);
    let b = rect(r.left() + 110., r.center().y - 14., r.width() - 182., 28.);
    let resp = ui
        .interact(b, ui.id().with(name), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::slider(true, *v as f64, name));
    let old = *v;
    if let Some(pos) = resp.interact_pointer_pos() {
        let t = ((pos.x - b.left()) / b.width()).clamp(0., 1.);
        *v = ((min + t * (max - min)) / step).round() * step;
    }
    if resp.has_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            *v += step;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            *v -= step;
        }
    }
    *v = v.clamp(min, max);
    let x = b.left() + (*v - min) / (max - min) * b.width();
    strip(ui, b.left(), b.center().y, b.width(), palette::line(), true);
    strip(
        ui,
        b.left(),
        b.center().y,
        x - b.left(),
        palette::accent(),
        true,
    );
    ui.painter().circle_filled(
        pos2(x, b.center().y),
        if resp.hovered() { 6. } else { 5. },
        palette::accent(),
    );
    let value = if matches!(kind, Slider::Speed) {
        format!("{v:.1}×").replace('.', ",")
    } else if *v < 0.01 {
        "Выкл.".to_owned()
    } else if step < 1. {
        format!("{v:.1} с")
    } else {
        format!("{v:.0} с")
    };
    text(ui, r.right_center(), RIGHT, &value, 13., FG);
    old != *v
}

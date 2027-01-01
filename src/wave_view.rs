use super::*;
use crate::palette;

const PRESETS: [(&str, &str, [u8; 3]); 8] = [
    ("Новогодний", "Сезон", [244, 155, 134]),
    ("Утро", "Ситуация", [241, 166, 211]),
    ("Медитация", "Ситуация", [165, 169, 250]),
    ("Спорт", "Ситуация", [120, 222, 174]),
    ("Поп", "Жанр", [244, 190, 154]),
    ("Хип-хоп", "Жанр", [186, 224, 132]),
    ("Весёлое", "Настроение", [239, 219, 125]),
    ("Рок", "Жанр", [250, 159, 117]),
];
fn emblem(ui: &Ui, at: Pos2, i: usize, c: C) {
    let brush = ui.painter();
    for row in -6i32..=6 {
        for col in -6i32..=6 {
            let d = (row * row + col * col) as f32;
            let x = col as f32;
            let y = row as f32;
            if d > 39. {
                continue;
            }
            let bright = match i {
                0 => y < 4. && x.abs() <= (y + 6.) * 0.46 || col == 0,
                1 => {
                    d < 9.
                        || row == 2
                        || row == 4
                        || row < 0 && (col == 0 || row == col || row == -col)
                }
                2 => (d.sqrt() * 2.2).sin() > 0.,
                3 => ((row + col + 20) % 5) < 2,
                4 => (x * y).cos() > 0.2,
                5 => col % 2 == 0 && row.abs() < [3, 5, 2, 6, 3, 4, 2][((col + 6) / 2) as usize],
                6 => row == -2 && col.abs() == 2 || row > 0 && (d.sqrt() - 3.4).abs() < 0.5,
                _ => x.abs() < 1. && y.abs() < 6. || (x + y * 0.55).abs() < 1.6,
            };
            brush.circle_filled(
                at + vec2(x * 3.1, y * 3.1),
                if bright { 1.35 } else { 0.75 },
                if bright { c } else { c.gamma_multiply(0.35) },
            );
        }
    }
}
fn mood(ui: &mut Ui, r: Rect, opt: &mut wave::Options) {
    let resp = ui
        .interact(r, ui.id().with("mood"), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    semantic(&resp, "Настроение. Стрелки меняют энергию и веселье");
    let field = r.shrink2(vec2(19., 34.));
    if let Some(p) = resp.interact_pointer_pos() {
        opt.fun = ((p.x - field.left()) / field.width()).clamp(0., 1.);
        opt.energy = ((field.bottom() - p.y) / field.height()).clamp(0., 1.);
        opt.preset = None;
    }
    if resp.has_focus() {
        for (k, dx, dy) in [
            (egui::Key::ArrowUp, 0., 0.05),
            (egui::Key::ArrowDown, 0., -0.05),
            (egui::Key::ArrowLeft, -0.05, 0.),
            (egui::Key::ArrowRight, 0.05, 0.),
        ] {
            if ui.input(|i| i.key_pressed(k)) {
                opt.fun = (opt.fun + dx).clamp(0., 1.);
                opt.energy = (opt.energy + dy).clamp(0., 1.);
                opt.preset = None;
            }
        }
    }
    fill(ui, r, PANEL);
    let accent = palette::accent();
    let edge = palette::line();
    outline(
        ui,
        r,
        if resp.has_focus() {
            palette::focus()
        } else {
            edge
        },
    );
    let p = pos2(
        field.left() + field.width() * opt.fun,
        field.bottom() - field.height() * opt.energy,
    );
    let paint = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let cols = (field.width() / 10.) as i32;
    let rows = (field.height() / 10.) as i32;
    for i in 0..=cols {
        for j in 0..=rows {
            let q = field.min
                + vec2(
                    field.width() * i as f32 / cols as f32,
                    field.height() * j as f32 / rows as f32,
                );
            let d = p.distance(q);
            let light = (-d * d / 4800.).exp();
            paint.circle_filled(q, 0.76 + light * 0.78, edge.lerp_to_gamma(accent, light));
        }
    }
    for k in (1..=12).rev() {
        paint.circle_filled(p, k as f32 * 3.5, accent.gamma_multiply_u8(3));
    }
    paint.circle_stroke(p, 11., (1., accent));
    star(ui, p, 9.);
    text(
        ui,
        r.left_top() + vec2(12., 16.),
        LEFT,
        "ЭНЕРГИЧНОЕ",
        11.,
        DIM,
    );
    text(
        ui,
        r.right_top() + vec2(-12., 16.),
        RIGHT,
        "ВЕСЁЛОЕ",
        11.,
        DIM,
    );
    text(
        ui,
        r.left_bottom() + vec2(12., -16.),
        LEFT,
        "ГРУСТНОЕ",
        11.,
        DIM,
    );
    text(
        ui,
        r.right_bottom() + vec2(-12., -16.),
        RIGHT,
        "СПОКОЙНОЕ",
        11.,
        DIM,
    );
}
impl App {
    pub(super) fn wave_screen(&mut self, ui: &mut Ui, r: Rect, frame: &eframe::Frame) {
        section(ui, r, "МОЙ ПОТОК");
        let body = r.shrink2(vec2(20., 18.));
        let mut launch = false;
        let mut save = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            egui::ScrollArea::vertical()
                .id_salt("wave_settings")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let w = ui.available_width() - 10.;
                    let stacked = w < 794.;
                    let gap = 22.;
                    let left = if stacked {
                        w
                    } else {
                        (w * 0.41).clamp(330., 545.)
                    };
                    let right = if stacked { w } else { w - left - gap };
                    let depth = if stacked {
                        380.
                    } else {
                        (body.height() - 112.).clamp(365., 536.)
                    };
                    let h = depth + 88. + if stacked { 360. } else { 0. };
                    let (all, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                    let x = all.left();
                    let y = all.top();
                    label(
                        ui,
                        rect(x + 3., y, w, 53.),
                        "Персональный поток",
                        if w > 600. { 43. } else { 34. },
                        FG,
                    );
                    let sy = y + 70.;
                    let track = rect(x, sy, left, depth - 194.);
                    let mut custom = false;
                    let opts = &mut self.radio.draft;
                    mood(ui, track, opts);
                    let ty = track.bottom() + 21.;
                    text(ui, pos2(x + 2., ty), LEFT, "Популярность", 13., FG);
                    text(
                        ui,
                        pos2(x + left - 2., ty),
                        RIGHT,
                        ["Редкое", "Разное", "Хиты"][opts.popular as usize],
                        12.,
                        palette::accent(),
                    );
                    let axis = rect(x + 3., ty + 10., left - 6., 27.);
                    let resp = ui
                        .interact(axis, ui.id().with("popular"), Sense::click_and_drag())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    resp.widget_info(|| {
                        egui::WidgetInfo::slider(true, opts.popular as f64, "Популярность")
                    });
                    if let Some(p) = resp.interact_pointer_pos() {
                        opts.popular =
                            (((p.x - axis.left()) / axis.width() * 2.).round() as u8).min(2);
                        custom = true;
                    }
                    if resp.has_focus() {
                        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                            opts.popular = opts.popular.saturating_sub(1);
                            custom = true;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                            opts.popular = (opts.popular + 1).min(2);
                            custom = true;
                        }
                    }
                    line(ui, axis.left(), axis.center().y, axis.width());
                    for i in 0..=2 {
                        let c = axis.left_center() + vec2(i as f32 * axis.width() / 2., 0.);
                        if opts.popular == i {
                            star(ui, c, 8.)
                        } else {
                            ui.painter().circle_filled(c, 3., DIM);
                        }
                    }
                    let filter = rect(x, ty + 46., left, 42.);
                    let clicked = hit(ui, filter);
                    semantic(&clicked, "Жанры и язык");
                    if clicked.hovered() {
                        fill(ui, filter, palette::hover())
                    }
                    outline(ui, filter, palette::line());
                    text(
                        ui,
                        filter.left_center() + vec2(12., 0.),
                        LEFT,
                        "Жанры и язык",
                        13.,
                        FG,
                    );
                    let genre = match opts.genres.len() {
                        0 => "Все".into(),
                        1 => wave::GENRES[opts.genres[0]].into(),
                        n => format!("Выбрано {n}"),
                    };
                    let lang = ["Все", "Русский", "Зарубежный", "Без слов"][opts.language];
                    label(
                        ui,
                        rect(x + 129., filter.top(), left - 164., 42.),
                        &format!("{genre} / {lang}"),
                        12.,
                        DIM,
                    );
                    self.art.icon(
                        ui,
                        8,
                        filter.right_center() - vec2(17., 0.),
                        15.,
                        palette::accent(),
                    );
                    if clicked.clicked() {
                        self.radio.filters = true
                    }
                    if custom {
                        opts.preset = None;
                    }
                    let name = if self.radio.loading {
                        "Загрузка…"
                    } else if self.radio.active.is_some() {
                        "Перезапустить поток"
                    } else {
                        "Запустить поток"
                    };
                    if self
                        .art
                        .pill(ui, rect(x, ty + 104., left - 98., 44.), 11, name, true)
                        && !self.radio.loading
                    {
                        launch = true;
                    }
                    if tab(
                        ui,
                        rect(x + left - 93., ty + 104., 93., 44.),
                        "Сбросить",
                        false,
                    ) {
                        *opts = Default::default();
                        save = true;
                    }
                    let px = if stacked { x } else { x + left + gap };
                    let py = if stacked { sy + depth + 20. } else { sy };
                    let ph = if stacked { 335. } else { depth - 24. };
                    let pw = (right - 10.) / 2.;
                    let rh = (ph - 30.) / 4.;
                    for (i, (title, kind, ink)) in PRESETS.into_iter().enumerate() {
                        let box_r = rect(
                            px + (i % 2) as f32 * (pw + 10.),
                            py + (i / 2) as f32 * (rh + 10.),
                            pw,
                            rh,
                        );
                        let resp = hit(ui, box_r);
                        semantic(&resp, title);
                        let [r, g, b] = ink;
                        let color = if palette::accent() == C::WHITE {
                            C::from_gray(
                                (0.213 * r as f32 + 0.715 * g as f32 + 0.072 * b as f32).round()
                                    as u8,
                            )
                        } else {
                            C::from_rgb(r, g, b)
                        };
                        let selected = opts.preset == Some(i);
                        fill(
                            ui,
                            box_r,
                            if selected || resp.hovered() {
                                palette::hover()
                            } else {
                                PANEL
                            },
                        );
                        outline(
                            ui,
                            box_r,
                            if selected {
                                color
                            } else if resp.hovered() {
                                palette::accent()
                            } else {
                                palette::line()
                            },
                        );
                        let c = box_r.left_center();
                        emblem(ui, c + vec2(32., 0.), i, color);
                        label(
                            ui,
                            rect(c.x + 61., c.y - 22., pw - 65., 24.),
                            title,
                            if pw < 193. { 13. } else { 15. },
                            if selected { color } else { FG },
                        );
                        label(ui, rect(c.x + 61., c.y + 3., pw - 65., 20.), kind, 11., DIM);
                        if resp.clicked() {
                            *opts = wave::Options {
                                preset: Some(i),
                                ..Default::default()
                            };
                            match i {
                                4 => opts.genres.push(0),
                                5 => opts.genres.push(1),
                                6 => opts.fun = 1.,
                                7 => opts.genres.push(2),
                                _ => (),
                            }
                            save = true;
                        }
                    }
                });
        });
        if self.radio.filters {
            let mut open = true;
            let mut done = false;
            egui::Window::new("Жанры и язык")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .open(&mut open)
                .show(ui.ctx(), |ui| {
                    ui.set_width(374.);
                    let opts = &mut self.radio.draft;
                    ui.label("Язык");
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in ["Все", "Русский", "Зарубежный", "Без слов"]
                            .into_iter()
                            .enumerate()
                        {
                            if ui.selectable_value(&mut opts.language, i, name).changed() {
                                opts.preset = None;
                            }
                        }
                    });
                    ui.separator();
                    ui.label("Жанры");
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in wave::GENRES.iter().enumerate() {
                            let active = opts.genres.contains(&i);
                            if ui.selectable_label(active, *name).clicked() {
                                if active {
                                    opts.genres.retain(|v| *v != i)
                                } else {
                                    opts.genres.push(i)
                                }
                                opts.preset = None;
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Все жанры").clicked() {
                            opts.genres.clear();
                            opts.preset = None
                        }
                        if ui.button("Готово").clicked() {
                            done = true
                        }
                    });
                });
            self.radio.filters = open && !done && !ui.input(|i| i.key_pressed(egui::Key::Escape));
            save |= !self.radio.filters;
        }
        if save {
            self.save_settings()
        }
        if launch {
            if self.guest() {
                self.login(frame, true)
            } else {
                self.request_wave(true)
            }
        }
    }
}

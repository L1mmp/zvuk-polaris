use super::*;
#[path = "gallery.rs"]
mod gallery;

fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}
fn caption(ui: &mut Ui, s: &str) {
    let r = row(ui, 32.);
    text(ui, r.left_center(), LEFT, s, 14., DIM);
}
fn choice(ui: &mut Ui, r: Rect, name: &str, on: bool) -> bool {
    let resp = hit(ui, r);
    semantic(&resp, name);
    if on || resp.hovered() {
        ui.painter().rect_filled(
            r,
            5.,
            if on {
                palette::hover()
            } else {
                C::from_gray(27)
            },
        );
    }
    text(
        ui,
        r.center(),
        MID,
        name,
        14.,
        if on { palette::accent() } else { FG },
    );
    resp.clicked()
}
fn options(ui: &mut Ui, names: &[&str], index: &mut u8) -> bool {
    let r = row(ui, 38.);
    let w = r.width() / names.len() as f32;
    ui.painter().rect_filled(r, 6., PANEL);
    for (i, name) in names.iter().enumerate() {
        let b = rect(r.left() + w * i as f32, r.top(), w, r.height()).shrink(2.);
        if choice(ui, b, name, i as u8 == *index) {
            *index = i as u8;
            return true;
        }
    }
    false
}
fn toggle(ui: &mut Ui, name: &str, on: &mut bool) -> bool {
    let r = row(ui, 42.);
    let resp = hit(ui, r);
    semantic(&resp, name);
    if resp.clicked() {
        *on = !*on
    }
    text(
        ui,
        r.left_center(),
        LEFT,
        name,
        15.,
        if resp.hovered() {
            palette::accent()
        } else {
            FG
        },
    );
    let p = r.right_center() - vec2(20., 0.);
    ui.painter().rect_filled(
        Rect::from_center_size(p, vec2(36., 20.)),
        10.,
        if *on {
            palette::accent()
        } else {
            C::from_gray(52)
        },
    );
    ui.painter().circle_filled(
        p + vec2(if *on { 8. } else { -8. }, 0.),
        7.,
        if *on { BASE } else { DIM },
    );
    resp.clicked()
}

impl App {
    fn appearance_settings(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        caption(
            ui,
            &format!("Акцентный цвет  ·  {}", palette::NAMES[self.accent]),
        );
        let area = row(ui, 60.);
        let w = (area.width() / palette::NAMES.len() as f32).min(55.);
        for (i, name) in palette::NAMES.iter().enumerate() {
            let c = area.left_center() + vec2((i as f32 + 0.5) * w, 0.);
            let resp = hit(ui, square(c, w.min(44.)));
            semantic(&resp, name);
            let ink = palette::color(i);
            ui.painter().circle_filled(c, 13., ink);
            if self.accent == i || resp.hovered() {
                ui.painter().circle_stroke(c, 18., (1.5, ink));
            }
            if resp.on_hover_text(*name).clicked() {
                self.accent = i;
                palette::apply(ui.ctx(), i);
                changed = true;
            }
        }
        ui.add_space(14.);
        caption(ui, "Точечная текстура и свечение");
        changed |= options(
            ui,
            &["Выкл.", "Мягко", "Выраженно"],
            &mut self.texture_strength,
        );
        ui.add_space(14.);
        caption(
            ui,
            &format!("Значок в трее  ·  {}", tray_art::NAMES[self.tray_design]),
        );
        let area = row(ui, 46.);
        let w = area.width() / tray_art::NAMES.len() as f32;
        for (i, name) in tray_art::NAMES.iter().enumerate() {
            let rect = square(
                area.left_center() + vec2((i as f32 + 0.5) * w, 0.),
                w.min(42.),
            );
            let resp = hit(ui, rect);
            semantic(&resp, name);
            if self.tray_design == i || resp.hovered() {
                ui.painter().rect_filled(rect, 4., palette::hover());
            }
            ui.painter().image(
                self.art.designs[i].id(),
                square(rect.center(), (w - 8.).min(32.)),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                C::WHITE,
            );
            if resp.on_hover_text(*name).clicked() {
                self.set_icon(ui.ctx(), i);
                changed = true;
            }
        }
        ui.add_space(14.);
        caption(ui, "Эффекты");
        changed |= toggle(ui, "Звёзды под курсором", &mut self.effects);
        changed |= toggle(ui, "Спектр плеера", &mut self.panes.spectrum);
        if !self.motion {
            caption(ui, "Анимация отключена в Windows");
        }
        ui.add_space(22.);
        caption(ui, "Окно");
        changed |= toggle(ui, "Сворачивать в трей при закрытии", &mut self.to_tray);
        changed
    }

    fn profile_stats(&mut self, ui: &mut Ui) {
        let header = row(ui, 36.);
        text(ui, header.left_center(), LEFT, "Моя фонотека", 15., FG);
        let refresh = if self.stats_pending {
            ui.put(
                square(header.right_center() - vec2(16., 0.), 18.),
                egui::Spinner::new().color(palette::accent()),
            );
            false
        } else {
            self.art.button(
                ui,
                24,
                header.right_center() - vec2(16., 0.),
                "Обновить статистику",
                DIM,
            )
        };
        if (self.stats.is_none() || refresh)
            && !self.stats_pending
            && self.auth.is_none()
            && let Some(api) = self.api.clone()
            && !api.guest
        {
            let session = self.attempt;
            self.stats_pending = true;
            self.bus
                .work(move || Msg::Stats(session, listening::Stats::load(&api)));
        }
        let counts = self.stats.as_ref().map(|s| s.library).unwrap_or_default();
        let data = [
            (
                "Любимое",
                self.hearts_loaded.then_some(self.liked.len()),
                Page::Favorites,
            ),
            ("Артисты", counts[0], Page::Artists),
            ("Альбомы", counts[1], Page::Albums),
            ("Плейлисты", counts[2], Page::Playlists),
        ];
        let area = row(ui, 72.);
        let width = (area.width() + 6.) / 4.;
        let mut go = None;
        for (i, (name, total, page)) in data.into_iter().enumerate() {
            let tile = rect(
                area.left() + i as f32 * width,
                area.top(),
                width - 6.,
                area.height(),
            );
            let response = hit(ui, tile);
            let value = total.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
            semantic(&response, &format!("{name} · {value}"));
            ui.painter().rect_filled(
                tile,
                6.,
                if response.hovered() {
                    palette::hover()
                } else {
                    PANEL
                },
            );
            text(
                ui,
                tile.center() - vec2(0., 10.),
                MID,
                &value,
                22.,
                palette::accent(),
            );
            text(ui, tile.center() + vec2(0., 16.), MID, name, 12., FG);
            if response.clicked() {
                go = Some(page);
            }
        }
        ui.add_space(16.);
        let area = row(ui, 34.);
        text(ui, area.left_center(), LEFT, "Артисты в истории", 15., FG);
        if self.art.button(
            ui,
            8,
            area.right_center() - vec2(16., 0.),
            "Открыть историю",
            DIM,
        ) {
            go = Some(Page::Recent);
        }
        if let Some(recent) = self.stats.as_ref().and_then(|s| s.recent.as_ref()) {
            if recent.top.is_empty() {
                caption(ui, "В истории пока нет треков с артистами");
            } else {
                caption(
                    ui,
                    &format!("По последним записям в истории · {}", recent.tracks),
                );
                for artist in &recent.top {
                    let area = row(ui, 37.);
                    let response = hit(ui, area);
                    semantic(&response, &format!("{} · {}", artist.name, artist.count));
                    let name_width = area.width() * 0.48;
                    let width = area.width() - name_width - 42.;
                    let x = area.left() + name_width;
                    label(
                        ui,
                        rect(area.left(), area.top(), name_width - 10., area.height()),
                        &artist.name,
                        14.,
                        if response.hovered() {
                            palette::accent()
                        } else {
                            FG
                        },
                    );
                    strip(ui, x, area.center().y, width, palette::line(), true);
                    strip(
                        ui,
                        x,
                        area.center().y,
                        width * artist.count as f32 / recent.top[0].count as f32,
                        palette::accent(),
                        true,
                    );
                    text(
                        ui,
                        area.right_center(),
                        RIGHT,
                        &artist.count.to_string(),
                        14.,
                        FG,
                    );
                    if response.clicked() {
                        go = Some(Page::Artist(artist.id.clone(), artist.name.clone()));
                    }
                }
            }
        } else {
            caption(
                ui,
                if self.stats_pending {
                    "Загружаем историю…"
                } else {
                    "Не удалось загрузить историю"
                },
            );
        }
        if let Some(page) = go {
            self.open(page);
        }
    }

    fn account_settings(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let area = row(ui, 116.);
        let center = area.left_center() + vec2(51., 0.);
        self.portrait(ui, center, 100.);
        let description = if self.avatar.is_some() {
            "Фото профиля Звука"
        } else {
            "Стандартный значок профиля"
        };
        ui.interact(
            square(center, 100.),
            ui.id().with("profile-avatar"),
            Sense::hover(),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, description));
        label(
            ui,
            rect(
                area.left() + 126.,
                area.top() + 11.,
                area.width() - 128.,
                48.,
            ),
            self.profile_name(),
            32.,
            FG,
        );
        text(
            ui,
            area.left_center() + vec2(126., 22.),
            LEFT,
            if self.guest() {
                "Гостевой режим"
            } else {
                "Профиль Звука"
            },
            14.,
            DIM,
        );
        if !self.guest() {
            self.profile_stats(ui);
        } else {
            caption(ui, "Войдите, чтобы увидеть свою фонотеку и историю");
        }
        ui.add_space(16.);
        let area = row(ui, 42.);
        if self.auth.is_some() {
            text(ui, area.left_center(), LEFT, "Загружаем профиль…", 14., DIM);
        } else if self.art.pill(
            ui,
            area,
            if self.guest() { 10 } else { 24 },
            if self.guest() {
                "Войти в Звук"
            } else {
                "Обновить сессию Звука"
            },
            true,
        ) {
            self.login(frame, self.guest());
            self.settings = false;
        }
        ui.add_space(12.);
        let area = row(ui, 40.);
        if self.art.pill(ui, area, 20, "Выйти из приложения", false) {
            self.bus.send(Msg::Quit)
        }
    }

    fn player_settings(&mut self, ui: &mut Ui) -> bool {
        caption(ui, "Алгоритм перемешивания");
        let modes = shuffle::Mode::ALL;
        let mut selected = self.order.mode() as u8;
        let changed = options(ui, &modes.map(shuffle::Mode::name), &mut selected)
            && self.order.set_mode(modes[selected as usize]);
        caption(ui, self.order.mode().description());
        ui.add_space(12.);
        caption(ui, "Горячие клавиши");
        for (key, action) in [
            ("Пробел", "Воспроизведение и пауза"),
            ("Ctrl K", "Поиск в Звуке"),
            ("Ctrl F", "Фильтр списка"),
            ("Ctrl + / −", "Масштаб интерфейса"),
            ("ПКМ", "Очередь и плейлисты"),
            ("↑ / ↓", "Выбрать трек"),
            ("Enter", "Включить выбранный трек"),
            ("Esc", "Закрыть настройки"),
        ] {
            let area = row(ui, 46.);
            line(ui, area.left(), area.bottom(), area.width());
            text(ui, area.left_center(), LEFT, action, 14., FG);
            text(ui, area.right_center(), RIGHT, key, 13., palette::accent());
        }
        changed
    }

    fn preview(&mut self, ui: &Ui, r: Rect) {
        if self.preferences_tab == 2 {
            self.portrait(ui, r.center(), r.width().min(r.height()).min(320.) * 0.86);
        } else if self.panes.mode == 2 {
            let item = self.queue.get(self.pos);
            let name = item.map_or("Тишина", |t| t.title.as_str());
            ui.painter()
                .with_clip_rect(r)
                .text(r.center(), MID, name, font(30.), FG);
        } else {
            let area = r.shrink2(vec2(8., 30.));
            let scene = self.illustration(ui, area, true);
            let name = self.custom.name(scene);
            text(
                ui,
                r.center_bottom() - vec2(0., 8.),
                MID,
                name,
                14.,
                palette::accent(),
            );
        }
    }

    pub(super) fn preferences_view(&mut self, ui: &mut Ui, r: Rect, frame: &eframe::Frame) {
        let wide = r.width() >= 800.;
        let mini = !wide && r.height() < 540.;
        let staged = wide && r.height() >= 485. && r.width() >= 910. && self.preferences_tab == 0;
        let left = r.left() + if wide { r.width() * 0.047 } else { 4. };
        let w = if wide {
            (r.width() * 0.42).clamp(400., 540.)
        } else {
            r.width() - 8.
        };
        lettering::heading(ui, rect(left, r.top() + 10., w, 44.), "Настройки", 3.55, FG);
        let mini_preview =
            mini && (self.preferences_tab == 1 || self.preferences_tab == 0 && w >= 535.);
        if self.preferences_tab == 0 {
            let jump = rect(
                left + w - 120. - if mini_preview { 170. } else { 0. },
                r.top() + 14.,
                120.,
                34.,
            );
            if self.art.pill(ui, jump, 28, "Свои GIF", false) {
                self.panes.tune = false;
                self.custom.scroll = true;
            }
        }
        let y = r.top() + 70.;
        let tabs = [
            "Заставки",
            if w < 520. {
                "Вид"
            } else {
                "Оформление"
            },
            "Профиль",
            "Плеер",
            "Импорт",
        ];
        let tab_width = w / tabs.len() as f32;
        for (i, s) in tabs.iter().enumerate() {
            if tab(
                ui,
                rect(left + tab_width * i as f32, y, tab_width, 37.),
                s,
                self.preferences_tab == i,
            ) {
                self.preferences_tab = i;
                if i == 0 {
                    self.custom.to_top = true;
                }
            }
        }
        let body = rect(left, y + 54., w, (r.bottom() - y - 64.).max(60.));
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt(("prefs", self.preferences_tab))
                .auto_shrink([false, false]);
            if self.preferences_tab == 0 && std::mem::take(&mut self.custom.to_top) {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                if !wide && !mini && self.preferences_tab < 2 {
                    let preview = row(ui, 178.);
                    self.preview(ui, preview);
                    ui.add_space(8.);
                }
                let changed = match self.preferences_tab {
                    0 => self.gallery(ui, !staged),
                    1 => self.appearance_settings(ui),
                    4 => {
                        self.transfer_panel(ui, frame, wide);
                        false
                    }
                    3 => self.player_settings(ui),
                    _ => {
                        self.account_settings(ui, frame);
                        false
                    }
                };
                if changed {
                    self.save_settings()
                }
                ui.add_space(15.);
            });
        });
        if mini_preview && self.panes.mode != 2 {
            self.illustration(ui, rect(r.right() - 170., r.top() - 8., 164., 76.), true);
        }
        if staged && self.preferences_tab == 0 {
            let x = left + w + r.width() * 0.045;
            if self.stage(
                ui,
                rect(x, r.top() + 16., r.right() - x - 8., r.height() - 26.),
            ) {
                self.save_settings()
            }
        } else if wide && self.preferences_tab == 4 {
            let x = left + w + r.width() * 0.045;
            let area = rect(x, y + 54., r.right() - x - 25., body.height());
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                ui.set_clip_rect(area);
                egui::ScrollArea::vertical()
                    .id_salt("csv-groups")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.transfer.destinations(ui));
            });
        } else if wide {
            let x = left + w + r.width() * 0.04;
            self.preview(
                ui,
                rect(
                    x,
                    r.top() + 30.,
                    r.right() - x - 14.,
                    (r.height() - 80.).max(80.),
                ),
            );
        }
    }
}

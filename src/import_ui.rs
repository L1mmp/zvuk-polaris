use super::*;

// Длинное имя файла и сообщения об ошибках не должны расширять колонку.
fn paragraph(ui: &mut Ui, message: &str, color: C) {
    let content = egui::RichText::new(message).font(font(13.)).color(color);
    ui.add(egui::Label::new(content).wrap());
}

fn guide(ui: &mut Ui) {
    for (number, title, body) in [
        (
            "01",
            "Подготовьте GIF",
            "Обрежьте видео до короткой петли и экспортируйте в GIF с частотой 12–24 кадра/с. Возьмите кадр 320 × 192 или пропорции 5∶3. Лучше всего читаются яркие контуры на чёрном или прозрачном фоне.",
        ),
        (
            "02",
            "Добавьте файл",
            "Нажмите «Добавить GIF» и выберите файл. Чтобы добавить несколько сразу, откройте «Папку» и скопируйте туда GIF. Под каждой своей заставкой есть кнопки «Цвета» и удаления.",
        ),
        (
            "03",
            "Выберите заставку",
            "В режиме «Сцена» нажмите на миниатюру. В «Миксе» отметьте несколько заставок. В Брайле можно оставить все цвета, выбрать оттенки или включить чёрно-белый режим. В ASCII используется цвет оформления.",
        ),
        (
            "04",
            "Если что-то пошло не так",
            "Если миниатюра не появилась, нажмите «Обновить». Для слишком большого файла сократите ролик или уменьшите кадр. Если картинка застыла, запустите музыку и включите «Движение».",
        ),
    ] {
        ui.add_space(12.);
        ui.horizontal_top(|ui| {
            ui.add(egui::Label::new(
                egui::RichText::new(number)
                    .font(font(13.))
                    .color(palette::accent()),
            ));
            ui.vertical(|ui| {
                paragraph(ui, title, FG);
                ui.add_space(3.);
                paragraph(ui, body, DIM);
                if number == "01" {
                    ui.add_space(4.);
                    paragraph(ui, "До 16 МиБ и 30 секунд, от 2 до 240 кадров. Каждая сторона до 1280 пикселей. В библиотеке до 128 файлов и 1600 кадров суммарно.", FG);
                } else if number == "02" {
                    ui.add_space(4.);
                    paragraph(
                        ui,
                        r"%LOCALAPPDATA%\ZvukNocturne\animations",
                        palette::accent(),
                    );
                }
            });
        });
    }
}

pub(super) fn controls(app: &mut App, ui: &mut Ui) -> bool {
    ui.add_space(8.);
    let head = row(ui, 36.);
    line(ui, head.left(), head.top(), head.width());
    let caption = format!("Свои заставки  ·  {}", app.custom.clips.len());
    text(ui, head.left_center(), LEFT, &caption, 14., FG);
    let help = if app.custom.guide {
        "Скрыть инструкцию"
    } else {
        "Как добавить"
    };
    let area = rect(head.right() - 158., head.top(), 158., head.height());
    let response = hit(ui, area);
    if std::mem::take(&mut app.custom.scroll) {
        response.scroll_to_me(Some(egui::Align::Min));
    }
    semantic(&response, help);
    let ink = if response.hovered() {
        FG
    } else {
        palette::accent()
    };
    text(
        ui,
        head.right_center() - vec2(21., 0.),
        RIGHT,
        help,
        13.,
        ink,
    );
    let center = head.right_center() - vec2(8., 0.);
    let dy = if app.custom.guide { -2. } else { 2. };
    for dx in [-4., 4.] {
        ui.painter()
            .line_segment([center + vec2(dx, -dy), center + vec2(0., dy)], (1.5, ink));
    }
    if response.clicked() {
        app.custom.guide = !app.custom.guide;
        if app.custom.guide {
            response.scroll_to_me(Some(egui::Align::Min));
        }
    }

    let bar = row(ui, 36.);
    let first = (bar.width() - 12.) * 0.41;
    let open = rect(bar.left(), bar.top(), first, bar.height());
    let rest = Rect::from_min_max(pos2(open.right() + 6., bar.top()), bar.max);
    let busy = app.custom.busy;
    let name = if busy {
        "Загрузка…"
    } else {
        "Добавить GIF"
    };
    let import = tile(ui, open, name, !busy);
    let accent = if busy { DIM } else { palette::accent() };
    let icon = open.width() >= 130. && !busy;
    if icon {
        app.art
            .icon(ui, 28, open.center() - vec2(50., 0.), 16., accent);
    }
    text(
        ui,
        open.center() + vec2(if icon { 10. } else { 0. }, 0.),
        MID,
        name,
        13.,
        accent,
    );
    if !busy && import.clicked() {
        app.import_animation();
    }
    let folder = segment(rest, 0, 2);
    let rescan = segment(rest, 1, 2);
    let show = tile(ui, folder, "Открыть папку заставок", false);
    text(ui, folder.center(), MID, "Папка", 13., FG);
    if show.on_hover_text("Открыть папку заставок").clicked() {
        app.open_animation_folder();
    }
    let scan = tile(ui, rescan, "Обновить список заставок", false);
    text(
        ui,
        rescan.center(),
        MID,
        "Обновить",
        13.,
        if busy { DIM } else { FG },
    );
    if !busy && scan.on_hover_text("Проверить файлы в папке").clicked() {
        app.rescan_animations();
    }

    if !app.custom.status.trim().is_empty() {
        ui.add_space(8.);
        paragraph(ui, &app.custom.status, FG);
    }
    if app.custom.guide {
        guide(ui);
    }
    false
}

use crate::gif_color::{Filter, Mode, SWATCHES};

pub(super) fn gif_actions(app: &mut App, ui: &mut Ui, r: Rect, id: u8) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let area = rect(r.left(), r.top(), r.width() - 35., r.height());
    let colors = tile(ui, area, "Цвета GIF", false);
    let mode = app.custom.filter(id).mode;
    let x = area.center().x;
    let y = area.center().y;
    if area.width() > 79. {
        for (i, c) in [
            C::from_rgb(255, 87, 104),
            C::from_rgb(255, 204, 82),
            C::from_rgb(87, 155, 255),
        ]
        .into_iter()
        .enumerate()
        {
            let color = if mode == Mode::Grayscale {
                C::from_gray(110 + 65 * i as u8)
            } else {
                c
            };
            ui.painter()
                .circle_filled(pos2(x - 29. + i as f32 * 5., y), 3.7, color);
        }
    }
    text(
        ui,
        pos2(x + if area.width() > 79. { 10. } else { 0. }, y),
        MID,
        "Цвета",
        12.,
        FG,
    );
    if colors
        .on_hover_text(format!("Цвета · {}", app.custom.name(id)))
        .clicked()
    {
        app.custom.edit(id, false);
    }
    let bin = rect(area.right() + 5., r.top(), 30., r.height());
    let delete = tile(ui, bin, "Удалить заставку", false);
    let c = if delete.hovered() {
        C::from_rgb(255, 130, 130)
    } else {
        DIM
    };
    let center = bin.center();
    let stroke = (1.3, c);
    ui.painter().rect_stroke(
        Rect::from_center_size(center + vec2(0., 2.), vec2(10., 10.)),
        2.,
        stroke,
        egui::StrokeKind::Inside,
    );
    for (dx, dy) in [(6., -5.), (2., -7.)] {
        ui.painter()
            .line_segment([center + vec2(-dx, dy), center + vec2(dx, dy)], stroke);
    }
    for dx in [-1.6, 1.6] {
        ui.painter()
            .line_segment([center + vec2(dx, 0.), center + vec2(dx, 4.)], stroke);
    }
    if delete
        .on_hover_text(format!("Удалить · {}", app.custom.name(id)))
        .clicked()
    {
        app.custom.edit(id, true);
    }
}

fn color_modes(ui: &mut Ui, f: &mut Filter) {
    let r = row(ui, 36.);
    for (i, (mode, name)) in [
        (Mode::Original, "Все цвета"),
        (Mode::Selective, "Оттенки"),
        (Mode::Grayscale, "Чёрно-белый"),
    ]
    .into_iter()
    .enumerate()
    {
        let a = segment(r, i, 3);
        let on = f.mode == mode;
        if tile(ui, a, name, on).clicked() {
            f.mode = mode;
        }
        text(
            ui,
            a.center(),
            MID,
            name,
            13.,
            if on { palette::accent() } else { FG },
        );
    }
    ui.add_space(12.);
    if f.mode != Mode::Selective {
        paragraph(
            ui,
            if f.mode == Mode::Original {
                "Точки Брайля сохраняют исходные цвета GIF."
            } else {
                "У каждой точки останется только яркость. Оригинал GIF сохранится."
            },
            DIM,
        );
        return;
    }
    for j in 0..2 {
        let r = row(ui, 54.);
        for i in 0..5 {
            let k = j * 5 + i;
            let (name, [red, green, blue]) = SWATCHES[k];
            let a = segment(r, i, 5);
            let on = &mut f.selected[k];
            if tile(ui, a, name, *on).clicked() {
                *on = !*on;
            }
            let p = a.center() - vec2(0., 9.);
            let c = C::from_rgb(red, green, blue);
            ui.painter()
                .circle_filled(p, 8.5, if *on { c } else { c.gamma_multiply(0.52) });
            if *on {
                let ink = if matches!(k, 0 | 5 | 6) { FG } else { BASE };
                let points = [vec2(-4., 0.), vec2(-1., 3.), vec2(4., -3.)].map(|d| p + d);
                ui.painter()
                    .line_segment([points[0], points[1]], (1.7, ink));
                ui.painter()
                    .line_segment([points[1], points[2]], (1.7, ink));
            }
            text(
                ui,
                a.center() + vec2(0., 12.),
                MID,
                name,
                if a.width() < 90. { 11. } else { 12. },
                if *on { FG } else { DIM },
            );
        }
        ui.add_space(6.);
    }
    let area = row(ui, 34.);
    text(ui, area.left_center(), LEFT, "Остальные", 13., DIM);
    let controls = rect(
        area.left() + 96.,
        area.top(),
        area.width() - 96.,
        area.height(),
    );
    for (i, title) in ["Скрыть", "Обесцветить"].into_iter().enumerate() {
        let a = segment(controls, i, 2);
        let on = f.hide_others == (i == 0);
        if tile(ui, a, title, on).clicked() {
            f.hide_others = i == 0;
        }
        text(
            ui,
            a.center(),
            MID,
            title,
            13.,
            if on { palette::accent() } else { FG },
        );
    }
}

impl App {
    pub(crate) fn gif_dialog(&mut self, ctx: &Context) {
        let Some(mut edit) = self.custom.editor else {
            self.art.gif_preview = None;
            return;
        };
        let id = edit.id;
        let mut close = false;
        let mut apply = false;
        let frame = egui::Frame::new()
            .fill(BASE)
            .inner_margin(18)
            .stroke((1., palette::line()))
            .corner_radius(10);
        let dialog = egui::Modal::new(egui::Id::new(("gif-dialog", id, edit.deleting)))
            .frame(frame)
            .backdrop_color(C::from_black_alpha(195));
        let modal = dialog.show(ctx, |ui| {
            let size = ctx.screen_rect().size();
            ui.set_width((size.x - 64.).clamp(300., if edit.deleting { 394. } else { 526. }));
            ui.spacing_mut().item_spacing.y = 0.;
            let head = row(ui, 27.);
            text(
                ui,
                head.left_center(),
                LEFT,
                if edit.deleting {
                    "Удалить заставку?"
                } else {
                    "Цвета GIF"
                },
                19.,
                FG,
            );
            close = self
                .art
                .button(ui, 20, head.right_center() - vec2(14., 0.), "Закрыть", DIM);
            let title = row(ui, 24.);
            label(ui, title, self.custom.name(id), 13., DIM);
            ui.add_space(10.);
            let can_apply;
            if edit.deleting {
                let message = concat!(
                    "Заставка исчезнет из галереи и микса. Файл переместится в папку ",
                    "«Удалённые» внутри папки заставок. Чтобы вернуть его, перенесите GIF обратно."
                );
                paragraph(ui, message, FG);
                can_apply = !self.custom.busy;
            } else {
                let compact = size.y < 635.;
                let area = row(ui, (size.y - 436.).clamp(88., 217.));
                ui.painter().rect_filled(area, 6., C::BLACK);
                let preview = self.art.gif_preview.get_or_insert_with(Default::default);
                preview.scene = id;
                preview.set_clip(self.custom.data(id), edit.draft);
                preview.allowed = self.motion;
                preview.playing = true;
                preview.motion = 1;
                preview.speed = self.panes.mix.speed;
                preview.detail = self.panes.detail.max(2);
                preview.draw(ui, area.shrink(5.), "gif-preview", 1, 0, None);
                ui.add_space(if compact { 8. } else { 14. });
                color_modes(ui, &mut edit.draft);
                can_apply =
                    edit.draft.mode != Mode::Selective || edit.draft.selected.contains(&true);
                if !can_apply {
                    ui.add_space(6.);
                    paragraph(
                        ui,
                        "Выберите хотя бы один оттенок.",
                        C::from_rgb(255, 179, 128),
                    );
                }
            }
            ui.add_space(16.);
            let buttons = row(ui, 38.);
            let cancel = segment(buttons, 0, 2);
            let confirm = segment(buttons, 1, 2);
            close |= tile(ui, cancel, "Отмена", false).clicked();
            text(ui, cancel.center(), MID, "Отмена", 14., FG);
            let caption = if edit.deleting {
                "Удалить"
            } else {
                "Применить"
            };
            let tint = if !can_apply {
                DIM
            } else if edit.deleting {
                C::from_rgb(255, 130, 130)
            } else {
                palette::accent()
            };
            apply = tile(ui, confirm, caption, can_apply).clicked() && can_apply;
            text(ui, confirm.center(), MID, caption, 14., tint);
        });
        if apply || close || modal.should_close() {
            self.custom.editor = None;
            self.art.gif_preview = None;
            if apply {
                if edit.deleting {
                    self.remove_animation(id);
                } else {
                    self.custom.apply_filter(id, edit.draft);
                    self.art.thumbnails.remove(&id);
                    self.save_settings();
                }
            }
        } else {
            self.custom.editor = Some(edit);
        }
    }
}

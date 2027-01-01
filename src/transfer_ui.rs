//! CSV import settings. Inspecting a file never starts a library update.
use super::*;
use crate::transfer::{self, Progress, report::Report};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(crate) struct Transfer {
    session: u64,
    ticket: u64,
    step: Step,
    progress: Progress,
    details: Report,
    notice: bool,
    saved: Option<String>,
}

#[derive(Default)]
enum Step {
    #[default]
    Choose,
    Reading,
    Invalid(String),
    Ready {
        path: PathBuf,
        preview: transfer::Preview,
        reorder: bool,
    },
    Running(Arc<AtomicBool>),
    Done(Option<String>),
}

pub(crate) enum TransferEvent {
    Inspected(u64, Option<Result<(PathBuf, transfer::Preview), String>>),
    Report(u64, Progress),
    Finished(u64, Result<Progress, String>, Report),
    Saved(u64, Option<String>),
}

enum Action {
    Pick,
    Start,
    Login,
    Save,
    Playlists,
    Favorites,
}

impl Transfer {
    pub(crate) fn reset(&mut self) {
        if let Step::Running(cancel) = &self.step {
            cancel.store(true, Ordering::Release);
        }
        // A native picker can outlive the settings tab, even within the same session.
        *self = Self {
            ticket: self.ticket.wrapping_add(1),
            ..Self::default()
        };
    }

    fn pick(&mut self, bus: &Bus) {
        self.ticket = self.ticket.wrapping_add(1);
        let ticket = self.ticket;
        self.step = Step::Reading;
        self.details = Report::default();
        self.saved = None;
        self.notice = false;
        self.progress = Progress::default();
        bus.work(move || {
            let selected = rfd::FileDialog::new()
                .set_title("Импорт CSV")
                .add_filter("Таблица CSV", &["csv"])
                .pick_file()
                .map(|path| transfer::inspect(&path).map(|preview| (path, preview)));
            Msg::Transfer(TransferEvent::Inspected(ticket, selected))
        });
    }

    fn start(&mut self, api: Api, bus: &Bus) {
        let Step::Ready {
            preview, reorder, ..
        } = std::mem::take(&mut self.step)
        else {
            return;
        };
        let ticket = self.ticket;
        self.progress = Progress {
            total: preview.count,
            stage: "Подготовка",
            ..Default::default()
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.step = Step::Running(cancel.clone());
        let reports = bus.clone();
        bus.work(move || {
            let mut details = Report::default();
            let result = transfer::run(&api, preview, reorder, &cancel, &mut details, |progress| {
                reports.send(Msg::Transfer(TransferEvent::Report(ticket, progress)));
            });
            details.finish();
            Msg::Transfer(TransferEvent::Finished(ticket, result, details))
        });
    }
}

impl App {
    pub(crate) fn transfer_event(&mut self, event: TransferEvent) {
        let state = &mut self.transfer;
        if state.session != self.attempt {
            return;
        }
        match event {
            TransferEvent::Inspected(ticket, file) if ticket == state.ticket => {
                state.step = match file {
                    None => Step::Choose,
                    Some(Err(message)) => Step::Invalid(message),
                    Some(Ok((path, preview))) => Step::Ready {
                        path,
                        preview,
                        reorder: false,
                    },
                };
            }
            TransferEvent::Report(ticket, progress) if ticket == state.ticket => {
                state.progress = progress;
            }
            TransferEvent::Saved(ticket, status) if ticket == state.ticket => {
                state.saved = status;
            }
            TransferEvent::Finished(ticket, result, details) if ticket == state.ticket => {
                state.details = details;
                state.notice = true;
                state.step = Step::Done(match result {
                    Ok(progress) => {
                        state.progress = progress;
                        None
                    }
                    Err(message) => Some(message),
                });
                // A failed or cancelled run can still have committed changes.
                if let Some(api) = self.api.clone().filter(|a| !a.guest) {
                    let session = self.attempt;
                    self.bus
                        .work(move || Msg::Hearts(session, api.collection(&Page::Favorites)));
                    if matches!(
                        self.page,
                        Page::Favorites | Page::Playlists | Page::Playlist(..)
                    ) {
                        self.refresh();
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn transfer_panel(&mut self, ui: &mut Ui, frame: &eframe::Frame, wide: bool) {
        let guest = self.guest() || self.auth.is_some();
        self.transfer.notice = false;
        let heading = row(ui, 38.);
        text(ui, heading.left_center(), LEFT, "Импорт CSV", 20., FG);
        let info = heading.right_center() - vec2(18., 0.);
        let help = hit(ui, square(info, 32.));
        semantic(&help, "Как подбираются треки");
        let active = help.hovered() || help.has_focus();
        let color = if active { palette::accent() } else { DIM };
        ui.painter().circle_stroke(info, 8., (1.2, color));
        text(ui, info, MID, "i", 13., color);
        if active {
            help.show_tooltip_ui(|ui|{
                egui::Frame::new().inner_margin(9).show(ui,|ui|{
                    ui.set_width((ui.ctx().screen_rect().width()-65.).clamp(210.,305.));
                    ui.spacing_mut().item_spacing.y=6.;
                    note(ui,"Как подбираются треки",palette::accent());
                    ui.separator();
                    note(ui,"Сверяем название (Song Name или Track Name) и исполнителя (Artist Name). Для фитов проверяем участников.",FG);
                    note(ui,"Если трек не найден, ищем по названию и ещё раз сверяем исполнителя. При нескольких совпадениях сравниваем альбомы (Album).",FG);
                    note(ui,"Пропускаем ремиксы, каверы и неоднозначные совпадения.",DIM);
                });
            });
        }
        ui.add_space(12.);
        ui.spacing_mut().item_spacing.y = 12.;
        let action = self.transfer.content(ui, &self.art, guest);
        if !wide {
            ui.add_space(12.);
            self.transfer.destinations(ui);
        }
        match action {
            Some(Action::Save) => {
                let state = &mut self.transfer;
                if let Step::Done(error) = &state.step {
                    let ticket = state.ticket;
                    let content = state.details.summary(&state.progress, error.as_deref());
                    state.saved = Some("Выберите папку для отчёта…".into());
                    self.bus.work(move || {
                        let status = rfd::FileDialog::new()
                            .set_title("Сохранить отчёт")
                            .add_filter("Текст", &["txt"])
                            .set_file_name("Polaris-import.txt")
                            .save_file()
                            .map(|path| match std::fs::write(path, content) {
                                Ok(()) => "Отчёт сохранён".into(),
                                Err(_) => "Не удалось сохранить отчёт".into(),
                            });
                        Msg::Transfer(TransferEvent::Saved(ticket, status))
                    });
                }
            }
            Some(Action::Login) if self.auth.is_none() => self.login(frame, true),
            Some(Action::Playlists) => self.open(Page::Playlists),
            Some(Action::Favorites) => {
                self.open(Page::Favorites);
            }
            Some(Action::Pick) if !guest => {
                self.transfer.session = self.attempt;
                self.transfer.pick(&self.bus);
            }
            Some(Action::Start) if !guest => {
                if let Some(api) = self.api.clone() {
                    self.transfer.start(api, &self.bus);
                }
            }
            _ => {}
        }
    }
}

fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}

fn note(ui: &mut Ui, content: &str, color: C) {
    ui.add(egui::Label::new(egui::RichText::new(content).size(14.).color(color)).wrap());
}

fn action(ui: &mut Ui, art: &Art, icon: usize, title: &str, primary: bool) -> bool {
    let area = row(ui, 40.);
    art.pill(ui, area, icon, title, primary)
}

fn counts(ui: &mut Ui, p: &Progress) {
    for (name, total) in [
        ("Добавлено", p.added),
        ("Перемещено", p.moved),
        ("Уже добавлено", p.existing),
        ("Создано плейлистов", p.created),
        ("Дубликаты", p.duplicates),
        ("Пропущено", p.skipped),
    ] {
        let r = row(ui, 18.);
        text(ui, r.left_center(), LEFT, name, 14., DIM);
        text(
            ui,
            r.right_center(),
            RIGHT,
            &total.to_string(),
            15.,
            palette::accent(),
        );
    }
}

impl Transfer {
    pub(super) fn banner(&mut self, ui: &mut Ui, r: Rect) -> Option<bool> {
        let p = &self.progress;
        let running = matches!(self.step, Step::Running(_));
        if !running && !self.notice {
            return None;
        }
        let status = match &self.step {
            Step::Running(cancel) => format!(
                "Импорт CSV   ·   {}   {}/{}",
                if cancel.load(Ordering::Acquire) {
                    "Остановка…"
                } else {
                    p.stage
                },
                p.processed,
                p.total
            ),
            Step::Done(Some(_)) => "Ошибка импорта CSV".to_owned(),
            _ => format!(
                "{}   ·   Добавлено {}",
                if p.cancelled {
                    "Импорт остановлен"
                } else {
                    "Импорт завершён"
                },
                p.added
            ),
        };
        let open = hit(
            ui,
            rect(
                r.left(),
                r.top(),
                r.width() - if running { 0. } else { 35. },
                r.height(),
            ),
        );
        semantic(&open, "Открыть отчёт об импорте CSV");
        fill(
            ui,
            r,
            if open.hovered() {
                palette::hover()
            } else {
                PANEL
            },
        );
        label(
            ui,
            rect(r.left() + 10., r.top(), r.width() - 155., r.height()),
            &status,
            13.,
            FG,
        );
        text(
            ui,
            r.right_center() - vec2(if running { 11. } else { 42. }, 0.),
            RIGHT,
            if running {
                "Подробнее"
            } else {
                "Отчёт"
            },
            13.,
            palette::accent(),
        );
        if running {
            let ratio = (p.processed as f32 / p.total.max(1) as f32).min(1.);
            strip(
                ui,
                r.left(),
                r.bottom(),
                r.width() * ratio,
                palette::accent(),
                true,
            );
        } else {
            let center = r.right_center() - vec2(16., 0.);
            let close = hit(ui, square(center, 28.));
            semantic(&close, "Скрыть уведомление");
            text(ui, center, MID, "×", 18., DIM);
            if close.clicked() {
                self.notice = false;
            }
        }
        Some(open.clicked())
    }

    pub(super) fn destinations(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 6.;
        let h = row(ui, 38.);
        if matches!(self.step, Step::Done(_)) {
            text(ui, h.left_center(), LEFT, "Отчёт об импорте", 18., FG);
            ui.add_space(6.);
            note(
                ui,
                &format!("Создано плейлистов  ·  {}", self.details.created.len()),
                palette::accent(),
            );
            for name in &self.details.created {
                note(ui, name, FG);
            }
            ui.add_space(12.);
            note(
                ui,
                &format!("Без добавления  ·  {}", self.details.records.len()),
                palette::accent(),
            );
            if self.details.records.is_empty() {
                note(ui, "Все строки обработаны без пропусков.", DIM);
            }
            let height = if ui.available_width() >= 550. {
                48.
            } else {
                66.
            };
            let spacing = ui.spacing().item_spacing.y;
            let top = ui.cursor().top();
            let first = (((ui.clip_rect().top() - top) / (height + spacing)).floor() as usize)
                .min(self.details.records.len());
            let last = (((ui.clip_rect().bottom() - top) / (height + spacing)).ceil() as usize)
                .min(self.details.records.len())
                .max(first);
            ui.add_space(first as f32 * (height + spacing));
            for entry in &self.details.records[first..last] {
                let r = row(ui, height);
                let name = format!("№{}   {}", entry.number, entry.track);
                let split = if height == 48. {
                    (r.width() * 0.49).min(310.)
                } else {
                    0.
                };
                label(
                    ui,
                    rect(r.left(), r.top(), r.width() - split, 23.),
                    &name,
                    14.,
                    FG,
                );
                label(
                    ui,
                    rect(r.left(), r.top() + 21., r.width() - split, 21.),
                    &entry.destination,
                    13.,
                    DIM,
                );
                let status = if split > 0. {
                    rect(r.right() - split, r.top() + 10., split, 24.)
                } else {
                    rect(r.left(), r.top() + 42., r.width(), 23.)
                };
                label(ui, status, entry.status, 13., palette::accent());
                ui.interact(r, ui.id().with(("skip", entry.number)), Sense::hover())
                    .on_hover_text(format!("{name}\n{} · {}", entry.destination, entry.status));
                line(ui, r.left(), r.bottom() + 2., r.width());
            }
            ui.add_space((self.details.records.len() - last) as f32 * (height + spacing));
            return;
        }
        let ready = matches!(self.step, Step::Ready { .. });
        text(
            ui,
            h.left_center(),
            LEFT,
            if ready {
                "Распределение"
            } else {
                "Куда попадут треки"
            },
            18.,
            FG,
        );
        if let Step::Ready { preview, .. } = &self.step {
            text(ui, h.right_center(), RIGHT, "Строк", 13., DIM);
            line(ui, h.left(), h.bottom(), h.width());
            ui.add_space(3.);
            let display = |ui: &mut Ui, g: &transfer::Group| {
                let r = row(ui, 32.);
                let fav = g.name.is_empty();
                let color = if fav { palette::accent() } else { FG };
                label(
                    ui,
                    rect(r.left(), r.top(), r.width() - 82., r.height()),
                    if fav { "Любимое" } else { &g.name },
                    15.,
                    color,
                );
                text(
                    ui,
                    r.right_center(),
                    RIGHT,
                    &g.count.to_string(),
                    14.,
                    color,
                );
                line(ui, r.left(), r.bottom() + 2., r.width());
            };
            for group in &preview.groups {
                display(ui, group);
            }
        } else {
            for (heading, explanation) in [
                (
                    "Есть название плейлиста",
                    "Сгруппируем строки по Playlist name. Для каждого названия создадим плейлист. Если у вас уже есть такой, добавим в начало только новые треки.",
                ),
                (
                    "Название пустое",
                    "Такие строки попадут в «Любимое». Если столбца с плейлистом нет, туда попадут все треки.",
                ),
            ] {
                ui.add_space(10.);
                note(ui, heading, palette::accent());
                note(ui, explanation, DIM);
            }
        }
    }

    fn content(&mut self, ui: &mut Ui, art: &Art, guest: bool) -> Option<Action> {
        if guest {
            note(ui, "Войдите в Звук, чтобы перенести треки из CSV.", FG);
            return action(ui, art, 4, "Войти", true).then_some(Action::Login);
        }
        let accent = palette::accent();
        let warning = C::from_rgb(255, 190, 144);
        match &mut self.step {
            Step::Choose | Step::Invalid(_) => {
                if let Step::Invalid(message) = &self.step {
                    note(ui, message, warning);
                }
                note(
                    ui,
                    "Выберите таблицу в UTF-8. Перед импортом вы увидите плейлисты и количество строк в каждом.",
                    FG,
                );
                note(
                    ui,
                    "Подойдут Song Name или Track Name и Artist Name, а также «Название» и «Исполнитель». Альбом необязателен.",
                    DIM,
                );

                return action(ui, art, 25, "Выбрать CSV", true).then_some(Action::Pick);
            }
            Step::Reading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Выбор и проверка CSV…");
                });
            }
            Step::Ready {
                path,
                preview,
                reorder,
            } => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                ui.add(egui::Label::new(egui::RichText::new(name.as_ref()).color(DIM)).truncate());
                note(
                    ui,
                    &format!("Записей для проверки · {}", preview.count),
                    accent,
                );
                note(ui, &format!("Столбцы  ·  {}", preview.columns), FG);
                let favorites = preview
                    .groups
                    .iter()
                    .find(|g| g.name.is_empty())
                    .map_or(0, |g| g.count);
                let named = preview.groups.len() - usize::from(favorites > 0);
                note(
                    ui,
                    &format!("Плейлистов  ·  {named}      В Любимое  ·  {favorites}"),
                    FG,
                );
                if named > 0 {
                    note(
                        ui,
                        "Создадим плейлисты по названиям из CSV. В свои одноимённые плейлисты добавим только недостающие треки в начало.",
                        DIM,
                    );
                }
                if favorites > 0 {
                    ui.checkbox(reorder, "Обновить порядок уже любимых треков");
                    if *reorder {
                        note(
                            ui,
                            "Плеер снимет и вернёт лайк. При сбое трек может исчезнуть из Любимого.",
                            warning,
                        );
                    }
                }
                if action(ui, art, 4, "Начать импорт", true) {
                    return Some(Action::Start);
                }
                if action(ui, art, 25, "Выбрать другой CSV", false) {
                    return Some(Action::Pick);
                }
            }
            Step::Running(cancel) => {
                let p = &self.progress;
                let stopping = cancel.load(Ordering::Acquire);
                let r = row(ui, 24.);
                label(
                    ui,
                    rect(r.left(), r.top(), r.width() - 110., r.height()),
                    if stopping {
                        "Остановка…"
                    } else {
                        p.stage
                    },
                    15.,
                    FG,
                );
                text(
                    ui,
                    r.right_center(),
                    RIGHT,
                    &format!("{} / {}", p.processed, p.total),
                    13.,
                    accent,
                );
                let bar = row(ui, 10.);
                let progress = (p.processed as f32 / p.total.max(1) as f32).min(1.);
                strip(
                    ui,
                    bar.left(),
                    bar.center().y,
                    bar.width(),
                    palette::line(),
                    true,
                );
                strip(
                    ui,
                    bar.left(),
                    bar.center().y,
                    bar.width() * progress,
                    accent,
                    true,
                );
                let track = row(ui, 22.);
                label(ui, track, &p.current, 13., DIM);
                counts(ui, p);
                note(
                    ui,
                    "Можно закрыть настройки и слушать музыку. При остановке уже добавленные треки и плейлисты сохранятся.",
                    DIM,
                );
                if !stopping && action(ui, art, 20, "Остановить импорт", false) {
                    cancel.store(true, Ordering::Release);
                }
            }
            Step::Done(error) => {
                let p = &self.progress;
                if let Some(message) = error {
                    note(ui, message, warning);
                } else {
                    note(
                        ui,
                        if p.cancelled {
                            "Импорт остановлен"
                        } else {
                            "Импорт завершён"
                        },
                        accent,
                    );
                }
                counts(ui, p);
                if action(ui, art, 25, "Сохранить отчёт", true) {
                    return Some(Action::Save);
                }
                if let Some(status) = &self.saved {
                    note(ui, status, DIM);
                }
                if action(ui, art, 5, "Открыть плейлисты", false) {
                    return Some(Action::Playlists);
                }
                if action(ui, art, 4, "Открыть Любимое", false) {
                    return Some(Action::Favorites);
                }
                if action(ui, art, 25, "Выбрать другой CSV", false) {
                    return Some(Action::Pick);
                }
            }
        }
        None
    }
}

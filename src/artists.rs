use super::*;

pub(super) fn request_image<'a>(
    images: &'a mut HashMap<String, Option<egui::ColorImage>>,
    tx: &mpsc::Sender<String>,
    url: &str,
) -> Option<&'a egui::ColorImage> {
    if url.is_empty() {
        return None;
    }
    if !images.contains_key(url) {
        if images.len() >= 48 {
            images.clear();
        }
        images.insert(url.to_owned(), None);
        let _ = tx.send(url.to_owned());
    }
    images.get(url).and_then(Option::as_ref)
}

impl App {
    pub(super) fn artist_heading(&mut self, ui: &Ui, r: Rect) {
        let artist = self.batch.artist.as_ref();
        let image =
            artist.and_then(|a| request_image(&mut self.covers, &self.downloader, &a.cover));
        let size = r.height().min(64.);
        self.art.grid.portrait(
            ui,
            r.left_center() + vec2(size * 0.5, 0.),
            size,
            image,
            self.panes.mode == 0,
        );
        let x = r.left() + size + 16.;
        let w = (r.right() - x).max(1.);
        let name = artist.map_or_else(|| self.page.title(), |a| a.title.as_str());
        lettering::heading(ui, rect(x, r.top() + 2., w, 36.), name, 3.2, FG);
        label(
            ui,
            rect(x, r.top() + 40., w, 19.),
            "Популярные треки",
            13.,
            palette::accent(),
        );
    }

    pub(super) fn search_artists(&mut self, ui: &mut Ui, area: Rect) -> Option<Page> {
        let total = self.batch.artists.len();
        if total == 0 {
            return None;
        }
        let count = ((area.width() / 207.) as usize).clamp(1, 5).min(total);
        let last = ((total - 1) / count) * count;
        let offset = &mut self.artist_offset;
        *offset = (*offset / count * count).min(last);
        let y = area.top() + 15.;
        text(ui, pos2(area.left(), y), LEFT, "Артисты", 15., FG);
        if total > count {
            let right = area.right() - 17.;
            if *offset > 0
                && self
                    .art
                    .button(ui, 7, pos2(right - 37., y), "Предыдущие артисты", DIM)
            {
                *offset -= count;
            }
            if *offset < last
                && self
                    .art
                    .button(ui, 8, pos2(right, y), "Следующие артисты", DIM)
            {
                *offset += count;
            }
            text(
                ui,
                pos2(right - 64., y),
                RIGHT,
                &format!(
                    "{}–{} из {}",
                    *offset + 1,
                    (*offset + count).min(total),
                    total
                ),
                12.,
                DIM,
            );
        }
        let stride = (area.width() + 8.) / count as f32;
        let mut target = None;
        for (i, a) in self
            .batch
            .artists
            .iter()
            .skip(*offset)
            .take(count)
            .enumerate()
        {
            let card = rect(
                area.left() + stride * i as f32,
                area.top() + 36.,
                stride - 8.,
                area.height() - 42.,
            );
            let action = hit(ui, card);
            semantic(&action, &format!("Открыть артиста {}", a.title));
            let hover = action.hovered() || action.has_focus();
            ui.painter()
                .rect_filled(card, 6., if hover { palette::hover() } else { PANEL });
            let size = card.height() - 14.;
            let face = card.left_center() + vec2(9. + size / 2., 0.);
            let image = request_image(&mut self.covers, &self.downloader, &a.cover);
            self.art
                .grid
                .portrait(ui, face, size, image, self.panes.mode == 0);
            let name_x = card.left() + size + 20.;
            label(
                ui,
                rect(
                    name_x,
                    card.top(),
                    card.right() - name_x - 28.,
                    card.height(),
                ),
                &a.title,
                14.,
                if hover { palette::accent() } else { FG },
            );
            self.art.icon(
                ui,
                8,
                card.right_center() - vec2(16., 0.),
                15.,
                if hover { palette::accent() } else { DIM },
            );
            if action.on_hover_text(&a.title).clicked() {
                target = a.target.clone();
            }
        }
        target
    }
}

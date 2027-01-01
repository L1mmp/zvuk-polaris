use super::*;

// Use the actual face for all scripts. Tracking keeps the short navigation headings airy.
pub(super) fn heading(ui: &Ui, r: Rect, name: &str, pitch: f32, ink: C) {
    let title = name.to_uppercase();
    let mut job = egui::text::LayoutJob::simple_singleline(title, font(pitch * 8.9), ink);
    job.sections[0].format.extra_letter_spacing = pitch * 0.56;
    let g = ui.fonts(|f| f.layout_job(job));
    if g.size().x > r.width() {
        label(ui, r, name, 23., ink);
    } else {
        ui.painter()
            .galley(r.left_center() - vec2(0., g.size().y * 0.5), g, ink);
    }
}
impl App {
    pub(super) fn profile_name(&self) -> &str {
        if self.guest() {
            return "Гость";
        }
        self.api
            .as_ref()
            .map(|api| api.profile.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Слушатель")
    }

    pub(super) fn portrait(&mut self, ui: &Ui, center: Pos2, size: f32) {
        self.art
            .grid
            .portrait(ui, center, size, self.avatar.as_ref(), self.panes.mode == 0);
    }
}

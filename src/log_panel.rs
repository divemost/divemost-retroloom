use eframe::egui::*;
use retroloom::api_log::{ApiLog, Entry, Level};
use std::{fmt::Write, sync::Arc, time::Instant};

#[derive(Default)]
pub struct LogPanel {
    pub log: ApiLog,
    pub open: bool,
    issues_only: bool,
    copied: Option<Instant>,
}

fn copy_text(entries: &[Arc<Entry>]) -> String {
    let mut text = format!(
        "Retroloom {} | ScreenScraper | UTC\n",
        env!("CARGO_PKG_VERSION")
    );
    for entry in entries {
        let _ = writeln!(
            text,
            "{}  {:8}  {}",
            entry.time,
            entry.level.label(),
            entry.text
        );
    }
    text
}

impl LogPanel {
    pub fn show(&mut self, ui: &mut Ui) {
        let max_height = (ui.available_height() - 230.).max(146.);
        let mut open = self.open;
        // Slides up from the footer when opened and back down when closed.
        Panel::bottom("api_log")
            .resizable(true)
            .drag_to_open(false)
            .size_range(146.0..=max_height)
            .default_size(246.)
            .frame(Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::symmetric(16, 10)))
            .show_collapsible(ui, &mut open, |ui| {
                let mut entries = self.log.snapshot();
                ui.horizontal(|ui| {
                    ui.heading("API log");
                    ui.weak("ScreenScraper  ·  UTC");
                    ui.add_space(10.);
                    ui.selectable_value(&mut self.issues_only, false, "All activity");
                    ui.selectable_value(&mut self.issues_only, true, "Warnings & errors");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.open = false;
                        }
                        if ui.add_enabled(!entries.is_empty(), Button::new("Clear")).clicked() {
                            self.log.clear();
                            entries.clear();
                            self.copied = None;
                        }
                        let copied = self.copied.is_some_and(|t| t.elapsed().as_secs() < 2);
                        if ui.add_enabled(!entries.is_empty(), Button::new(if copied { "Copied" } else { "Copy log" }))
                            .on_hover_text("Copy all retained entries, including filtered rows. No URLs, filenames or account details.")
                            .clicked() {
                            ui.ctx().copy_text(copy_text(&entries));
                            self.copied = Some(Instant::now());
                            ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
                        }
                    });
                });
                ui.separator();
                if entries.is_empty() {
                    ui.weak("Test your saved account or preview a game to see requests here.");
                } else if self.issues_only {
                    entries.retain(|e| e.level.issue());
                    if entries.is_empty() {
                        ui.weak("No warnings or errors in this log.");
                    }
                }
                let dark = ui.visuals().dark_mode;
                ui.spacing_mut().item_spacing.y = 2.;
                ui.spacing_mut().interact_size.y = 22.;
                ScrollArea::vertical().id_salt(self.issues_only).stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show_rows(ui, 22., entries.len(), |ui, range| {
                        for entry in &entries[range] {
                            let color = match entry.level {
                                Level::Error => ui.visuals().error_fg_color,
                                Level::Warning => ui.visuals().warn_fg_color,
                                Level::Request => if dark { Color32::from_rgb(99, 222, 196) } else { super::ACCENT },
                                Level::Reply => if dark { Color32::from_rgb(142, 199, 255) } else { Color32::from_rgb(31, 83, 151) },
                                Level::Info => ui.visuals().weak_text_color(),
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&entry.time).monospace().weak());
                                ui.add_sized([85., 22.], Label::new(RichText::new(entry.level.label()).color(color)).halign(Align::Min));
                                ui.add(Label::new(&entry.text).truncate()).on_hover_text(&entry.text);
                            });
                        }
                    });
            });
        // Dragging the panel below its minimum height closes it too.
        self.open &= open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_includes_version_and_context_until_cleared() {
        let log = ApiLog::default();
        log.note("Starting preview.");
        log.error("Missing game.");
        let text = copy_text(&log.snapshot());
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(text.contains("Starting preview.") && text.contains("Missing game."));
        log.clear();
        assert_eq!(copy_text(&log.snapshot()).lines().count(), 1);
    }
}

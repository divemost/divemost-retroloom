use crate::{icons as ic, success_color, theme::*};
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

fn zone(utc: bool) -> &'static str {
    if utc { "UTC" } else { "Local time" }
}

fn copy_text(entries: &[Arc<Entry>], utc: bool) -> String {
    let mut text = format!(
        "Retroloom {} | ScreenScraper | {}\n",
        env!("CARGO_PKG_VERSION"),
        zone(utc)
    );
    for entry in entries {
        let _ = writeln!(
            text,
            "{}  {:8}  {}",
            entry.clock(utc),
            entry.level.label(),
            entry.text
        );
    }
    text
}

/// Lucide's "copy" icon (two overlapping rounded squares), drawn because the
/// bundled icon font subset doesn't include it.
fn copy_icon(ui: &Ui, center: Pos2, size: f32, color: Color32) {
    let k = size / 24.;
    let at = |x: f32, y: f32| center + vec2(x - 12., y - 12.) * k;
    let stroke = Stroke::new((2. * k).max(1.), color);
    ui.painter().rect_stroke(
        Rect::from_min_max(at(8., 8.), at(22., 22.)),
        2. * k,
        stroke,
        StrokeKind::Middle,
    );
    let back = [
        (4., 16.),
        (2.6, 15.4),
        (2., 14.),
        (2., 4.),
        (2.6, 2.6),
        (4., 2.),
        (14., 2.),
        (15.4, 2.6),
        (16., 4.),
    ];
    ui.painter().add(Shape::line(
        back.iter().map(|&(x, y)| at(x, y)).collect(),
        stroke,
    ));
}

/// The API log toggle: no frame until hovered, in the footer while the log is
/// closed and in the log's header while it is open.
pub fn toggle(ui: &mut Ui, open: bool) -> bool {
    let arrow = if open {
        ic::CHEVRON_DOWN
    } else {
        ic::CHEVRON_UP
    };
    ui.add(
        Button::new((icon(ic::TERMINAL), "API log", icon(arrow)))
            .frame_when_inactive(false)
            .min_size(vec2(0., 32.)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .on_hover_text(if open {
        "Hide the API log"
    } else {
        "Show the API log"
    })
    .clicked()
}

impl LogPanel {
    pub fn show(&mut self, ui: &mut Ui, utc: bool) {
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
                    ui.weak(format!("ScreenScraper  ·  {}", zone(utc)));
                    ui.add_space(10.);
                    ui.selectable_value(&mut self.issues_only, false, "All activity");
                    ui.selectable_value(&mut self.issues_only, true, "Warnings & errors");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle(ui, true) {
                            self.open = false;
                        }
                        let copied = self.copied.is_some_and(|t| t.elapsed().as_secs() < 2);
                        let enabled = !entries.is_empty();
                        let copy = ui
                            .add_enabled(enabled, Button::new("").frame_when_inactive(false).min_size(vec2(32., 32.)))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if copied {
                                "Copied"
                            } else {
                                "Copy log: all retained entries, including filtered rows. No URLs, filenames or account details."
                            });
                        copy.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, "Copy log"));
                        let color = if !enabled {
                            ui.visuals().weak_text_color()
                        } else if copied {
                            success_color(ui.visuals())
                        } else {
                            ui.visuals().text_color()
                        };
                        if copied {
                            glyph(ui, copy.rect, ic::CHECK, 17., color);
                        } else {
                            copy_icon(ui, copy.rect.center(), 17., color);
                        }
                        if copy.clicked() {
                            ui.ctx().copy_text(copy_text(&entries, utc));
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
                                ui.label(RichText::new(entry.clock(utc)).monospace().weak());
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
        let text = copy_text(&log.snapshot(), false);
        assert!(text.contains(env!("CARGO_PKG_VERSION")) && text.contains("Local time"));
        assert!(text.contains("Starting preview.") && text.contains("Missing game."));
        assert!(copy_text(&log.snapshot(), true).contains("| UTC"));
        log.clear();
        assert_eq!(copy_text(&log.snapshot(), true).lines().count(), 1);
    }
}

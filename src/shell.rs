use super::*;

pub fn system_name(id: &str) -> String {
    match id {
        "gba" => "Game Boy Advance",
        "gb" => "Game Boy",
        "gbc" => "Game Boy Color",
        "nes" => "Nintendo NES",
        "snes" => "Super Nintendo",
        "nds" => "Nintendo DS",
        "n64" => "Nintendo 64",
        "psx" => "PlayStation",
        "megadrive" => "Mega Drive",
        "mastersystem" => "Master System",
        "gamegear" => "Game Gear",
        "segacd" => "Sega CD",
        "pcengine" => "PC Engine",
        "neogeo" => "Neo Geo",
        "fbneo" => "FinalBurn Neo",
        "arcade" => "Arcade",
        "virtualboy" => "Virtual Boy",
        "lynx" => "Atari Lynx",
        "wswan" => "WonderSwan",
        "wswanc" => "WonderSwan Color",
        _ => return id.to_uppercase(),
    }
    .to_owned()
}

fn window_edges(ctx: &Context) {
    use ResizeDirection::*;
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    let bounds = ctx.content_rect().shrink(5.);
    let dir = match (
        p.x < bounds.left(),
        p.x > bounds.right(),
        p.y < bounds.top(),
        p.y > bounds.bottom(),
    ) {
        (true, _, true, _) => NorthWest,
        (true, _, _, true) => SouthWest,
        (_, true, true, _) => NorthEast,
        (_, true, _, true) => SouthEast,
        (true, _, _, _) => West,
        (_, true, _, _) => East,
        (_, _, true, _) => North,
        (_, _, _, true) => South,
        _ => return,
    };
    ctx.set_cursor_icon(match dir {
        North | South => CursorIcon::ResizeVertical,
        East | West => CursorIcon::ResizeHorizontal,
        NorthEast | SouthWest => CursorIcon::ResizeNeSw,
        _ => CursorIcon::ResizeNwSe,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

/// The icon for a system: a handheld for portable systems, a gamepad otherwise.
fn system_icon(id: &str) -> &'static str {
    if matches!(id, "gb" | "gbc" | "gba" | "nds" | "gamegear" | "lynx") {
        ic::TABLET
    } else {
        ic::GAMEPAD_2
    }
}

/// A navigation entry folded to its icon, named in the tooltip.
fn rail_item(ui: &mut Ui, code: &str, tip: &str, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, tip));
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 5., ui.visuals().selection.bg_fill);
        p.rect_filled(area(r, 0., 3.), 2., accent(ui));
    } else if response.hovered() || response.has_focus() {
        p.rect_filled(r, 5., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    glyph(ui, r, code, 19., ui.visuals().text_color());
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

fn nav(ui: &mut Ui, code: &str, name: &str, count: usize, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 5., ui.visuals().selection.bg_fill);
        p.rect_filled(area(r, 0., 4.), 2., accent(ui));
    } else if response.hovered() || response.has_focus() {
        p.rect_filled(r, 5., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let fg = ui.visuals().text_color();
    let small = r.width() < 217.;
    let right = (count.to_string().len() as f32 * 9. + 4.).max(15.);
    glyph(
        ui,
        area(r, if small { 5. } else { 10. }, 24.),
        code,
        19.,
        fg,
    );
    let offset = if small { 32. } else { 42. };
    text(
        ui,
        area(r, offset, r.width() - offset - right - 8.),
        if small && name == "Game Boy Advance" && r.width() < 175. {
            "GBA"
        } else {
            name
        },
        FontId::proportional(if small { 13. } else { 15. }),
        fg,
        Align::Min,
    );
    text(
        ui,
        area(r, r.width() - right - 7., right),
        &count.to_string(),
        FontId::proportional(14.),
        fg,
        Align::Max,
    );
    response
        .on_hover_text(name)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

/// The last two parts of a library path, as shown in the title bar.
fn short_path(path: &Path) -> String {
    let parts: Vec<_> = path.iter().map(|p| p.to_string_lossy()).collect();
    parts[parts.len().saturating_sub(2)..].join(" / ")
}

/// A title bar icon button: no frame until hovered, like the library button.
fn bar_button(code: &str) -> Button<'static> {
    ghost(code).frame(true).frame_when_inactive(false)
}

impl Desktop {
    fn recent_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(240.);
        ui.label(RichText::new("Recent libraries").color(ui.visuals().weak_text_color()));
        let mut open = None;
        for path in &self.prefs.recent {
            let current = *path == self.root;
            if ui
                .selectable_label(current, short_path(path))
                .on_hover_text(path.display().to_string())
                .clicked()
                && !current
            {
                open = Some(path.clone());
            }
        }
        ui.separator();
        if ui.button((icon(ic::FOLDER_OPEN), "Open folder…")).clicked() {
            self.choose_folder();
        }
        if ui.button("Clear recent libraries").clicked() {
            self.prefs.recent.retain(|p| *p == self.root);
        }
        if let Some(path) = open {
            self.scan(path);
        }
    }

    pub fn choose_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.scan(path)
        }
    }

    fn refresh_button(&mut self, ui: &mut Ui, enabled: bool) -> bool {
        let response = ui
            .add_enabled(
                enabled,
                Button::new("")
                    .min_size(vec2(34., 32.))
                    .frame_when_inactive(false),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Rescan this library from disk");
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, "Rescan library"));
        let mut angle = 0.;
        if let Some(start) = self.refreshing {
            let turns = start.elapsed().as_secs_f32() / 0.8;
            if self.job.is_some() || turns < 1. {
                angle = turns.fract() * std::f32::consts::TAU;
                ui.ctx().request_repaint();
            } else {
                self.refreshing = None;
            }
        }
        let color = if self.refreshing.is_some() {
            accent(ui)
        } else {
            ui.visuals().text_color()
        };
        rotated(
            ui,
            response.rect.center(),
            ic::REFRESH_CW,
            symbol(19.),
            color,
            angle,
        );
        response.clicked()
    }

    pub fn chrome(&mut self, ui: &mut Ui, ready: bool) {
        let custom = cfg!(target_os = "windows");
        let ctx = ui.ctx().clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if custom && !maximized {
            window_edges(&ctx)
        }
        Panel::top("titlebar")
            .frame(
                Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(Margin::symmetric(14, 6)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.add(Image::new(logo).fit_to_exact_size(vec2(32., 32.)));
                    }
                    ui.label(title("Retroloom", 21.));
                    ui.add_space(8.);
                    ui.separator();
                    let path = self.root.display().to_string();
                    let short = if path.is_empty() {
                        "Open library…".to_owned()
                    } else {
                        short_path(&self.root)
                    };
                    let limit = (ui.available_width() - 470.).clamp(145., 360.);
                    let folder = Button::new((
                        icon(ic::FOLDER_OPEN),
                        RichText::new(short).size(15.),
                        icon(ic::CHEVRON_DOWN),
                    ))
                    .frame_when_inactive(false)
                    .truncate();
                    let library = ui
                        .add_enabled_ui(ready, |ui| {
                            ui.add_sized([limit.min(285.), 32.], folder)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(if path.is_empty() {
                                    "Open library"
                                } else {
                                    &path
                                })
                        })
                        .inner;
                    // With no recent libraries the button goes straight to the folder picker.
                    if self.prefs.recent.is_empty() {
                        if library.clicked() {
                            self.choose_folder()
                        }
                    } else {
                        Popup::menu(&library).show(|ui| self.recent_menu(ui));
                    }
                    if self.refresh_button(ui, ready && !path.is_empty()) {
                        self.scan(self.root.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if custom {
                            for (symbol, name, cmd) in [
                                (ic::X, "Close", ViewportCommand::Close),
                                (
                                    ic::SQUARE,
                                    "Maximize or restore",
                                    ViewportCommand::Maximized(!maximized),
                                ),
                                (ic::MINUS, "Minimize", ViewportCommand::Minimized(true)),
                            ] {
                                if ui.add(bar_button(symbol)).on_hover_text(name).clicked() {
                                    ctx.send_viewport_cmd(cmd)
                                }
                            }
                            ui.separator();
                        }
                        if ui
                            .add(bar_button(ic::SETTINGS))
                            .on_hover_text("Settings")
                            .clicked()
                        {
                            self.settings = true
                        }
                        // The metadata provider in use. Only ScreenScraper for now; a
                        // menu like the library one can offer others later.
                        ui.label("ScreenScraper").on_hover_text("Metadata provider");
                        let (dot, resp) = ui.allocate_exact_size(vec2(10., 14.), Sense::hover());
                        let (color, tip) = match self.connected {
                            Some(true) => (success_color(ui.visuals()), "Connected to ScreenScraper"),
                            Some(false) => (
                                ui.visuals().error_fg_color,
                                "Couldn't connect to ScreenScraper. Check your internet connection, or your account in Settings.",
                            ),
                            None if self.account_check.is_some() => (
                                ui.visuals().weak_text_color(),
                                "Checking the ScreenScraper connection…",
                            ),
                            None => (
                                ui.visuals().weak_text_color(),
                                "No ScreenScraper account saved. Add one in Settings.",
                            ),
                        };
                        ui.painter().circle_filled(dot.center(), 4.5, color);
                        resp.on_hover_text(tip);
                        if custom {
                            let drag =
                                ui.allocate_response(ui.available_size(), Sense::click_and_drag());
                            if drag.double_clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized))
                            }
                            if drag.drag_started() {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag)
                            }
                        }
                    });
                });
            });
        Panel::bottom("footer")
            .frame(
                Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(Margin::symmetric(18, 6)),
            )
            .show(ui, |ui| {
                if self.job.is_some() {
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.control.stop.store(true, Ordering::Relaxed);
                        }
                        if self.total > 0 {
                            if ui
                                .button(if self.control.paused.load(Ordering::Relaxed) {
                                    "Resume"
                                } else {
                                    "Pause"
                                })
                                .clicked()
                            {
                                self.control.paused.fetch_xor(true, Ordering::Relaxed);
                            }
                            ui.add(
                                ProgressBar::new(self.started.len() as f32 / self.total as f32)
                                    .text(format!("{} / {}", self.started.len(), self.total)),
                            );
                        } else {
                            ui.spinner();
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if self.info.starts_with("Finished") && self.errors.is_empty() {
                        ui.label(icon(ic::CHECK).color(success_color(ui.visuals())));
                    } else if self.info.starts_with("Stopped") || !self.errors.is_empty() {
                        ui.label(icon(ic::TRIANGLE_ALERT).color(ui.visuals().warn_fg_color));
                    }
                    let reserve = 148.;
                    ui.add_sized(
                        [(ui.available_width() - reserve).max(100.), 30.],
                        Button::new(&self.info)
                            .frame(false)
                            .right_text("")
                            .truncate()
                            .sense(Sense::hover()),
                    )
                    .on_hover_text(&self.info);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // While the log is open, its toggle sits in the log's header.
                        if !self.activity.open && log_panel::toggle(ui, false) {
                            self.activity.open = true;
                        }
                    });
                });
            });
    }

    /// The library navigation. Hiding it slides it into a rail that keeps the
    /// scope and system icons, each named in its tooltip.
    pub fn sidebar(&mut self, ui: &mut Ui, w: f32) {
        let width = (w * 0.168).clamp(174., 282.);
        let fill = ui.visuals().panel_fill;
        let rail = Panel::left("library_rail")
            .exact_size(46.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(5, 14)),
            );
        let full = Panel::left("library_navigation")
            .exact_size(width)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(8, 14)),
            );
        let (attention, missing) = self.counts.unwrap_or_default();
        let scopes = [
            (Scope::All, ic::LAYOUT_GRID, "All games", self.rows.len()),
            (
                Scope::Attention,
                ic::TRIANGLE_ALERT,
                "Needs attention",
                attention,
            ),
            (Scope::Missing, ic::IMAGE, "Missing artwork", missing),
        ];
        let systems: Vec<_> = self
            .systems
            .iter()
            .map(|(id, n)| (id.clone(), system_icon(id), system_name(id), *n))
            .collect();
        let current = |scope: Scope| self.system.is_empty() && self.scope == scope;
        let mut next = None;
        let mut open = !self.nav_collapsed;
        let mut flip = false;
        Panel::show_switched(ui, &mut open, rail, full, |ui, expanded| {
            ui.spacing_mut().item_spacing.y = 4.;
            if !expanded {
                if panel_toggle(ui, true, true, "Show library") {
                    flip = true;
                }
                ui.add_space(6.);
                ScrollArea::vertical()
                    .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (scope, symbol, name, n) in scopes {
                            if rail_item(ui, symbol, &format!("{name} · {n}"), current(scope)) {
                                next = Some((scope, String::new()));
                            }
                        }
                        ui.add_space(6.);
                        ui.separator();
                        ui.add_space(6.);
                        for (id, symbol, name, n) in &systems {
                            if rail_item(ui, symbol, &format!("{name} · {n}"), self.system == *id)
                            {
                                next = Some((Scope::All, id.clone()));
                            }
                        }
                    });
                return;
            }
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let header = ui
                        .horizontal(|ui| {
                            ui.add_space(10.);
                            ui.label(title("Library", 16.).weak());
                        })
                        .response
                        .rect;
                    let hide = Rect::from_center_size(
                        pos2(ui.max_rect().right() - 18., header.center().y),
                        vec2(36., 36.),
                    );
                    if panel_toggle_at(ui, hide, true, false, "Hide library") {
                        flip = true;
                    }
                    ui.add_space(5.);
                    for (scope, symbol, name, n) in scopes {
                        if nav(ui, symbol, name, n, current(scope)) {
                            next = Some((scope, String::new()));
                        }
                    }
                    ui.add_space(12.);
                    ui.separator();
                    ui.add_space(10.);
                    ui.horizontal(|ui| {
                        ui.add_space(10.);
                        ui.label(title("Systems", 16.).weak());
                    });
                    ui.add_space(4.);
                    for (id, symbol, name, n) in &systems {
                        if nav(ui, symbol, name, *n, self.system == *id) {
                            next = Some((Scope::All, id.clone()));
                        }
                    }
                });
        });
        self.nav_collapsed = !open ^ flip;
        if let Some((scope, system)) = next {
            self.scope = scope;
            self.system = system;
            self.reveal = true;
        }
    }
}

use super::*;
use shell::system_name;

struct Columns {
    tick: Rect,
    thumb: Rect,
    game: Rect,
    system: Rect,
    run: Rect,
    art: Rect,
}
fn columns(r: Rect) -> Columns {
    let w = r.width();
    let compact = w < 610.;
    let start = if compact { 65. } else { 104. };
    let art = if compact {
        44.
    } else {
        (w * 0.18).clamp(125., 172.)
    };
    let run = if compact {
        87.
    } else {
        (w * 0.18).clamp(115., 165.)
    };
    let system = if compact {
        52.
    } else {
        (w * 0.145).clamp(85., 140.)
    };
    let end = w - art - run - system;
    Columns {
        tick: area(r, 1., 28.),
        thumb: area(r, 32., start - 42.),
        game: area(r, start, end - start - 6.),
        system: area(r, end, system - 5.),
        run: area(r, end + system, run - 4.),
        art: area(r, w - art, art),
    }
}
pub fn picture(ui: &Ui, tex: &TextureHandle, rect: Rect, fill: bool) {
    let size = tex.resolution_vec2();
    let scale = rect.size() / size;
    let (to, uv) = if fill {
        let span = scale / scale.max_elem();
        (rect, Rect::from_center_size(pos2(0.5, 0.5), span))
    } else {
        (
            Rect::from_center_size(rect.center(), size * scale.min_elem()),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        )
    };
    Image::new(tex).uv(uv).corner_radius(5).paint_at(ui, to);
}

pub fn placeholder(ui: &Ui, r: Rect, label: &str, loading: bool) {
    let p = ui.painter();
    p.rect_filled(r, 5., ui.visuals().faint_bg_color);
    let muted = ui.visuals().weak_text_color();
    if r.width() < 85. || loading {
        glyph(ui, r, ic::IMAGE, r.width().min(24.), muted);
        return;
    }
    let c = r.center() - vec2(0., 14.);
    let w = r.width().min(r.height()).clamp(60., 155.) * 0.52;
    let amber = ui.visuals().warn_fg_color;
    let stroke = Stroke::new(2., amber);
    let cartridge = Rect::from_center_size(c, vec2(w, w * 0.72));
    p.rect_stroke(cartridge, 4., stroke, StrokeKind::Inside);
    p.rect_stroke(
        Rect::from_center_size(c - vec2(0., w * 0.135), vec2(w * 0.67, w * 0.42)),
        2.,
        stroke,
        StrokeKind::Inside,
    );
    for a in [-0.38, 0.38] {
        let x = c.x + w * a;
        p.line_segment([pos2(x, c.y - 0.32 * w), pos2(x, c.y + 0.32 * w)], stroke);
    }
    text(
        ui,
        Rect::from_center_size(c + vec2(0., w * 0.36 + 21.), vec2(r.width() - 6., 22.)),
        label,
        FontId::proportional(14.),
        muted,
        Align::Center,
    );
}

impl Desktop {
    pub fn last_run(&self, i: usize) -> (&'static str, &'static str) {
        let path = &self.rows[i].rom.path;
        let msg = self
            .status
            .get(path)
            .map(String::as_str)
            .unwrap_or_default();
        match self.progress.get(path) {
            Some(RowState::Saved) => (ic::CHECK, "Saved"),
            Some(RowState::Failed) => (ic::X, "Failed"),
            Some(RowState::Prepared) if self.previewing => (ic::EYE, "Preview"),
            Some(RowState::Prepared) => (ic::CHECK, "Prepared"),
            _ if msg.starts_with("Skipped") => (ic::MINUS, "Skipped"),
            Some(RowState::Working) => ("", "Working"),
            _ if self.errors.contains(path) => (ic::X, "Failed"),
            _ if msg.starts_with("Select ") => (ic::TRIANGLE_ALERT, "Review"),
            _ => (ic::MINUS, "Idle"),
        }
    }

    fn header(&mut self, ui: &mut Ui, indices: &[usize], picked: usize) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 37.), Sense::hover());
        let c = columns(r);
        let all = picked == indices.len() && picked > 0;
        tick_box(
            ui,
            c.tick,
            if all || picked == 0 { Some(all) } else { None },
        );
        let mark = ui
            .interact(c.tick, ui.scope_id().with("all"), Sense::click())
            .on_hover_text("Select all visible games (Ctrl+A)");
        mark.widget_info(|| {
            WidgetInfo::selected(Role::CheckBox, true, all, "Select all visible games")
        });
        if mark.clicked() {
            for &i in indices {
                self.rows[i].ticked = !all;
            }
        }
        for (rect, name, field) in [
            (c.game, "Game", Some(Field::Title)),
            (c.system, "System", Some(Field::System)),
            (c.run, "Last run", None),
            (
                c.art,
                if c.art.width() < 70. {
                    "Art"
                } else {
                    "Artwork"
                },
                None,
            ),
        ] {
            let fg = ui.visuals().weak_text_color();
            text(
                ui,
                rect,
                name,
                bold(if r.width() < 610. { 12. } else { 14. }),
                fg,
                Align::Min,
            );
            if let Some(field) = field {
                if self.prefs.sort == field
                    || (field == Field::Title && self.prefs.sort == Field::Filename)
                {
                    let x = if field == Field::Title { 45. } else { 57. };
                    if rect.width() > x + 16. {
                        glyph(
                            ui,
                            area(rect, x, 16.),
                            if self.prefs.descending {
                                ic::ARROW_DOWN
                            } else {
                                ic::ARROW_UP
                            },
                            15.,
                            fg,
                        );
                    }
                }
                let response = ui
                    .interact(rect, ui.scope_id().with(name), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Sort by {}", field.label()));
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if response.clicked() {
                    self.prefs.descending = self.prefs.sort == field && !self.prefs.descending;
                    self.prefs.sort = field;
                    self.reveal = true;
                }
            }
        }
        ui.painter().hline(r.x_range(), r.bottom(), rule(ui));
    }

    fn item(&mut self, ui: &mut Ui, i: usize, r: Rect, grid: bool) -> Option<(usize, bool)> {
        let row = &self.rows[i];
        let response = ui.interact(r, ui.scope_id().with(("game", i)), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, true, self.selected == Some(i), &row.filename)
        });
        let v = ui.visuals();
        let p = ui.painter();
        let fg = v.text_color();
        let weak = v.weak_text_color();
        let selected = self.selected == Some(i);
        let hover = response.hovered() || response.has_focus();
        let cover = self.art.texture(&self.root, row, i, 0, false);
        let health = self.art.cover(i);
        let tick;
        let (symbol, state) = self.last_run(i);
        let state_color = match state {
            "Saved" => success_color(v),
            "Failed" => v.error_fg_color,
            "Review" => v.warn_fg_color,
            _ => weak,
        };
        let run = |target: Rect| {
            if state == "Working" {
                Spinner::new().size(15.).paint_at(ui, target);
            } else {
                glyph(ui, target, symbol, 17., state_color);
            }
        };
        if grid {
            let frame = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 55.));
            if let Ok(tex) = cover {
                p.rect_filled(frame, 5., v.faint_bg_color);
                picture(ui, &tex, frame, false);
            } else {
                placeholder(
                    ui,
                    frame,
                    if health == Art::Unreadable {
                        "Check cover"
                    } else {
                        "Cover missing"
                    },
                    health == Art::Checking,
                );
            }
            if hover || selected || row.ticked {
                p.rect_stroke(
                    frame.expand(2.),
                    7.,
                    Stroke::new(
                        if selected { 3. } else { 1.5 },
                        if selected || row.ticked {
                            accent(ui)
                        } else {
                            weak
                        },
                    ),
                    StrokeKind::Outside,
                );
            }
            tick = Rect::from_min_size(r.min + vec2(6., 6.), vec2(24., 24.));
            if hover
                || row.ticked
                // Layer-aware, so a window over the list doesn't highlight rows under it.
                || ui.rect_contains_pointer(r)
            {
                p.rect_filled(tick, 4., v.extreme_bg_color);
                tick_box(ui, tick, Some(row.ticked));
            }
            if !matches!(state, "Idle" | "Skipped") {
                let target = tick.translate(vec2(r.width() - 36., 0.));
                p.rect_filled(target, 4., v.extreme_bg_color);
                run(target);
            }
            let line =
                Rect::from_min_size(frame.left_bottom() + vec2(0., 6.), vec2(r.width(), 24.));
            text(ui, line, row.name(), bold(16.), fg, Align::Center);
            text(
                ui,
                line.translate(vec2(0., 22.)),
                &row.rom.system.to_uppercase(),
                FontId::proportional(14.),
                weak,
                Align::Center,
            );
        } else {
            if selected {
                p.rect_filled(r, 4., v.selection.bg_fill);
                p.rect_filled(area(r, 0., 3.), 1., accent(ui));
            } else if hover
                || row.ticked
                // Layer-aware, so a window over the list doesn't highlight rows under it.
                || ui.rect_contains_pointer(r)
            {
                p.rect_filled(r, 4., v.widgets.hovered.weak_bg_fill);
            }
            p.hline(r.x_range(), r.bottom(), rule(ui));
            let c = columns(r);
            tick = c.tick;
            tick_box(ui, tick, Some(row.ticked));
            let thumb = Rect::from_center_size(
                c.thumb.center(),
                vec2(c.thumb.width(), c.thumb.width().min(48.)),
            );
            if let Ok(tex) = cover {
                picture(ui, &tex, thumb, true)
            } else {
                placeholder(ui, thumb, "", true);
            }
            let compact = r.width() < 610.;
            let size = if compact { 13. } else { 15. };
            text(
                ui,
                c.game.translate(vec2(0., -11.)),
                row.name(),
                bold(size + 1.),
                fg,
                Align::Min,
            );
            text(
                ui,
                c.game.translate(vec2(0., 11.)),
                &row.filename,
                FontId::proportional(size - 1.),
                weak,
                Align::Min,
            );
            text(
                ui,
                c.system,
                &row.rom.system.to_uppercase(),
                FontId::proportional(size - 1.),
                fg,
                Align::Min,
            );
            run(area(c.run, 0., 19.));
            text(
                ui,
                area(c.run, 23., c.run.width() - 23.),
                state,
                FontId::proportional(size),
                if state == "Failed" { state_color } else { fg },
                Align::Min,
            );
            let issue = matches!(health, Art::Missing | Art::Unreadable);
            let color = if issue { v.warn_fg_color } else { weak };
            glyph(
                ui,
                area(c.art, 0., 22.),
                if issue { ic::TRIANGLE_ALERT } else { ic::IMAGE },
                18.,
                color,
            );
            if !compact {
                text(
                    ui,
                    area(c.art, 27., c.art.width() - 27.),
                    health.label(),
                    FontId::proportional(14.),
                    if issue { color } else { fg },
                    Align::Min,
                );
            }
        }
        if response.has_focus() {
            p.rect_stroke(r, 3., Stroke::new(1.5, accent(ui)), StrokeKind::Inside);
        }
        let toggle = ui.interact(tick, ui.scope_id().with(("pick", i)), Sense::click());
        toggle.widget_info(|| {
            WidgetInfo::selected(
                Role::CheckBox,
                true,
                row.ticked,
                format!("Select {}", row.filename),
            )
        });
        if toggle.clicked() {
            return Some((i, true));
        }
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.label(&row.filename);
                ui.label(format!("{state} · Artwork {}", health.label()));
                if let Some(msg) = self.status.get(&row.rom.path) {
                    ui.label(msg);
                }
            });
        response.clicked().then_some((i, false))
    }

    fn items(&mut self, ui: &mut Ui, indices: &[usize], picked: usize) {
        let grid = self.prefs.gallery;
        let w = ui.available_width();
        let cols = if grid {
            if (610.0..966.0).contains(&w) {
                4
            } else {
                ((w + 16.) / 188.).floor().max(2.) as usize
            }
        } else {
            1
        };
        let gutter = 18.;
        let width = (w - 10. - (cols - 1) as f32 * gutter) / cols as f32;
        let height = if grid {
            width * self.art.aspect.unwrap_or(1.29) + 72.
        } else {
            66.
        };
        ui.spacing_mut().item_spacing.y = 0.;
        if !grid {
            self.header(ui, indices, picked);
        } else {
            ui.add_space(12.);
        }
        let mut scroll = ScrollArea::vertical().id_salt(grid).auto_shrink(false);
        if std::mem::take(&mut self.reveal) {
            let index = indices
                .iter()
                .position(|&i| Some(i) == self.selected)
                .unwrap_or(0);
            scroll = scroll.vertical_scroll_offset(
                ((index / cols) as f32 * height - ui.available_height() * 0.32).max(0.),
            );
        }
        let mut clicked = None;
        scroll.show_rows(ui, height, indices.len().div_ceil(cols), |ui, range| {
            for n in range {
                let (line, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                for col in 0..cols {
                    let Some(&i) = indices.get(n * cols + col) else {
                        break;
                    };
                    let r = if grid {
                        Rect::from_min_size(
                            line.min + vec2(5. + col as f32 * (width + gutter), 4.),
                            vec2(width, height - 17.),
                        )
                    } else {
                        line
                    };
                    if let Some(hit) = self.item(ui, i, r, grid) {
                        clicked = Some(hit);
                    }
                }
            }
        });
        if let Some((i, on_box)) = clicked {
            self.pick(i, on_box, indices, ui.input(|s| s.modifiers));
        }
    }

    fn pick(&mut self, i: usize, on_box: bool, indices: &[usize], modifiers: Modifiers) {
        let range = self.anchor.filter(|_| modifiers.shift).and_then(|anchor| {
            let a = indices.iter().position(|&j| j == anchor)?;
            let b = indices.iter().position(|&j| j == i)?;
            Some(a.min(b)..=a.max(b))
        });
        if let Some(range) = range {
            for &j in &indices[range] {
                self.rows[j].ticked = true;
            }
        } else if on_box || modifiers.command {
            self.rows[i].ticked = !self.rows[i].ticked;
            self.anchor = Some(i);
        } else {
            self.anchor = Some(i);
            self.select(i);
        }
    }
    fn filters(&mut self, ui: &mut Ui) {
        ui.set_min_width(215.);
        let weak = ui.visuals().weak_text_color();
        let mut clear_filter = false;
        ui.vertical(|ui| {
            ui.label(RichText::new("Sort by").color(weak));
            ComboBox::from_id_salt("sort")
                .selected_text(self.prefs.sort.label())
                .show_ui(ui, |ui| {
                    for field in Field::ALL {
                        ui.selectable_value(&mut self.prefs.sort, field, field.label());
                    }
                });
            let direction = if self.prefs.descending {
                "Descending"
            } else {
                "Ascending"
            };
            if ui
                .button(direction)
                .on_hover_text("Reverse the order. Games without a value stay last.")
                .clicked()
            {
                self.prefs.descending = !self.prefs.descending;
            }
            ui.separator();
            ui.label(RichText::new("Filter").color(weak));
            let current = self.filter.as_ref().map(|(field, _)| *field);
            ComboBox::from_id_salt("filter_field")
                .selected_text(current.map_or("None", Field::filter_label))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), "None").clicked() {
                        self.filter = None;
                    }
                    for field in Field::FILTERS {
                        if ui
                            .selectable_label(current == Some(field), field.filter_label())
                            .clicked()
                            && current != Some(field)
                        {
                            self.filter = Some((field, None));
                        }
                    }
                });
            if let Some((field, value)) = &mut self.filter {
                let field = *field;
                let rows = &self.rows;
                let (system, query) = (&self.system, &self.query);
                ComboBox::from_id_salt("filter_value")
                    .width(190.)
                    .selected_text(value.as_deref().unwrap_or("Any"))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(value.is_none(), "Any").clicked() {
                            *value = None;
                        }
                        // Values are counted only while the list is open.
                        let base = searched(rows, system, query);
                        for (v, n) in library_view::values(rows, &base, field) {
                            let button =
                                Button::selectable(value.as_deref() == Some(v.as_str()), &v)
                                    .right_text(n.to_string());
                            if ui.add(button).clicked() {
                                *value = Some(v);
                            }
                        }
                    });
                clear_filter = ui.button("Clear").clicked();
            }
        });
        if clear_filter {
            self.filter = None;
        }
    }
    pub fn browser(&mut self, ui: &mut Ui, indices: &[usize], chosen: &[usize], ready: bool) {
        let wide = ui.available_width() > 660.;
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .inner_margin(if wide { 19 } else { 11 }),
            )
            .show(ui, |ui| {
                if self.rows.is_empty() {
                    ui.add_space(((ui.available_height() - 215.) * 0.42).max(0.));
                    ui.vertical_centered(|ui| {
                        if let Some(logo) = &self.logo {
                            ui.add(Image::new(logo).fit_to_exact_size(vec2(68., 68.)));
                        }
                        ui.label(title(
                            if self.root.as_os_str().is_empty() {
                                "Open a ROM library"
                            } else {
                                "No supported games found"
                            },
                            26.,
                        ));
                        ui.label("Drop a roms folder or mounted KNULLI card here.");
                        ui.weak("Scanning leaves your files unchanged.");
                        ui.add_space(12.);
                        if ui
                            .add_enabled(ready, action(ic::FOLDER_OPEN, "Choose folder…"))
                            .clicked()
                        {
                            self.choose_folder()
                        }
                    });
                    return;
                }
                let heading = match self.scope {
                    Scope::All if !self.system.is_empty() => system_name(&self.system),
                    Scope::All => "All games".into(),
                    Scope::Attention => "Needs attention".into(),
                    Scope::Missing => "Missing artwork".into(),
                };
                let total = self.ticked();
                // Hidden picks must never turn a selected-only scrape into a full batch.
                let active = if total == 0 { indices } else { chosen };
                let n = active.len();
                let games = |rows: &[Row]| {
                    active
                        .iter()
                        .map(|&i| rows[i].rom.clone())
                        .collect::<Vec<_>>()
                };
                let mut preview = false;
                let mut confirm = false;
                let compact = ui.available_width() < 540.;
                ui.horizontal(|ui| {
                    let count = format!("{heading}  {}", indices.len());
                    let limit = (ui.available_width() - if compact { 275. } else { 376. }).max(75.);
                    let (r, response) = ui.allocate_exact_size(vec2(limit, 40.), Sense::hover());
                    let font = bold(if wide { 26. } else { 19. });
                    let galley = ui.painter().layout_no_wrap(
                        heading.clone(),
                        font.clone(),
                        ui.visuals().text_color(),
                    );
                    let tw = galley.size().x;
                    text(
                        ui,
                        area(r, 0., limit - 54.),
                        &heading,
                        font,
                        ui.visuals().text_color(),
                        Align::Min,
                    );
                    let x = (tw + 10.).min(limit - 50.);
                    text(
                        ui,
                        area(r, x, limit - x),
                        &indices.len().to_string(),
                        FontId::proportional(if wide { 20. } else { 15. }),
                        ui.visuals().weak_text_color(),
                        Align::Min,
                    );
                    response.on_hover_text(count);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let caption = if compact {
                            format!("Scrape {n}")
                        } else if total == 0 {
                            format!("Scrape {n} {}", plural(n))
                        } else {
                            format!("Scrape {n} selected")
                        };
                        confirm = ui
                            .add_enabled(ready && n > 0, action(ic::DOWNLOAD, caption))
                            .clicked();
                        let b = if compact {
                            Button::new("Preview XML")
                        } else {
                            Button::new((icon(ic::EYE), "Preview changes"))
                        };
                        preview = ui
                            .add_enabled(
                                ready && n > 0,
                                b.min_size(vec2(44., 38.)).stroke(outline(ui)),
                            )
                            .on_hover_text("Show proposed gamelist.xml changes. Uses API quota without saving files.")
                            .clicked();
                    });
                });
                ui.add_space(2.);
                ui.horizontal(|ui| {
                    let space =
                        (ui.available_width() - if compact { 155. } else { 212. }).max(100.);
                    Frame::new()
                        .stroke(outline(ui))
                        .corner_radius(6)
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.set_width(space - 22.);
                            ui.horizontal(|ui| {
                                ui.label(icon(ic::SEARCH).weak());
                                let width = (space
                                    - if self.query.is_empty() { 58. } else { 102. })
                                .max(50.);
                                ui.add(
                                    TextEdit::singleline(&mut self.query)
                                        .frame(Frame::NONE)
                                        .desired_width(width)
                                        .hint_text("Search title, file, publisher…"),
                                );
                                if !self.query.is_empty() && ui.add(ghost(ic::X)).clicked() {
                                    self.query.clear()
                                }
                            });
                        });
                    let button = if compact {
                        Button::new(icon(ic::FILTER))
                    } else {
                        Button::new((icon(ic::FILTER), "Filter"))
                    };
                    let filter = ui
                        .add(
                            button
                                .selected(self.filter.is_some())
                                .stroke(outline(ui))
                                .min_size(vec2(40., 38.)),
                        )
                        .on_hover_text("Filter and sort");
                    Popup::menu(&filter)
                        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| self.filters(ui));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 1.;
                        for (grid, symbol, label) in [
                            (true, ic::GRID_2X2, "Cover gallery"),
                            (false, ic::LIST, "Library list"),
                        ] {
                            let selected = grid == self.prefs.gallery;
                            let color = if selected {
                                accent(ui)
                            } else {
                                ui.visuals().text_color()
                            };
                            let b = Button::new(icon(symbol).color(color))
                                .selected(selected)
                                .min_size(vec2(if compact { 38. } else { 46. }, 38.))
                                .stroke(if selected {
                                    Stroke::new(1., color)
                                } else {
                                    outline(ui)
                                });
                            let res = ui.add(b).on_hover_text(label);
                            res.widget_info(|| {
                                WidgetInfo::selected(Role::Button, true, selected, label)
                            });
                            if res.clicked() {
                                self.prefs.gallery = grid;
                                self.reveal = true;
                            }
                        }
                    });
                });
                let failed = active
                    .iter()
                    .filter(|&&i| self.errors.contains(&self.rows[i].rom.path))
                    .copied()
                    .collect::<Vec<_>>();
                if total > 0 || !failed.is_empty() || self.filter.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        if total > 0 {
                            ui.label(format!(
                                "{} selected · {} hidden",
                                chosen.len(),
                                total - chosen.len()
                            ));
                            if ui
                                .add_enabled(ready && n > 0, Button::new("Refresh metadata"))
                                .on_hover_text(
                                    "Update the selected games’ metadata, keeping all media.",
                                )
                                .clicked()
                            {
                                self.metadata_refresh = true;
                                self.confirm = Some(games(&self.rows));
                            }
                            if ui.link("Clear selection").clicked() {
                                self.untick_all()
                            }
                        }
                        if let Some((field, value)) = &self.filter
                            && ui
                                .button(format!(
                                    "{}  {}  ×",
                                    field.label(),
                                    value.as_deref().unwrap_or("Any")
                                ))
                                .clicked()
                        {
                            self.filter = None;
                        }
                        if !failed.is_empty()
                            && ui
                                .add_enabled(
                                    ready,
                                    Button::new(format!("Retry {} failed", failed.len())),
                                )
                                .clicked()
                        {
                            self.confirm =
                                Some(failed.iter().map(|&i| self.rows[i].rom.clone()).collect());
                        }
                    });
                }
                if preview {
                    self.preview_request = Some(games(&self.rows))
                }
                if confirm {
                    self.confirm = Some(games(&self.rows))
                }
                if indices.is_empty() {
                    ui.add_space(10.);
                    ui.weak("No games match this view.");
                    return;
                }
                self.items(ui, indices, chosen.len());
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_survives_view_changes_and_filtered_ranges_only_tick_visible_games() {
        let d = tempfile::tempdir().unwrap();
        let sys = d.path().join("gba");
        std::fs::create_dir(&sys).unwrap();
        for name in ["Air.gba", "Boat.gba", "Car.gba"] {
            std::fs::write(sys.join(name), b"test").unwrap();
        }
        let (root, rows) = library(d.path().into(), String::new(), &Control::default()).unwrap();
        let mut app = Desktop {
            root,
            rows,
            ..Default::default()
        };
        app.refresh_view();
        let all = app.view.clone();
        app.pick(all[2], false, &all, Modifiers::NONE);
        app.prefs.gallery = true;
        app.query = "r".into();
        app.refresh_view();
        let shown = app.view.clone();
        assert_eq!(shown, [all[0], all[2]]);
        assert_eq!(app.selected, Some(all[2]));
        app.pick(shown[0], false, &shown, Modifiers::SHIFT);
        assert_eq!(app.ticked(), 2);
        assert!(!app.rows[all[1]].ticked);
        app.prefs.gallery = false;
        app.query.clear();
        app.refresh_view();
        assert_eq!(app.selected, Some(all[2]));
        assert_eq!(app.ticked(), 2);
    }
}

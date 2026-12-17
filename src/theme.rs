use eframe::egui::*;

pub const MINT: Color32 = Color32::from_rgb(93, 243, 203);
pub const INK: Color32 = Color32::from_rgb(8, 19, 26);
pub const ACCENT: Color32 = Color32::from_rgb(10, 110, 93);
pub fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { MINT } else { ACCENT }
}
pub fn rule(ui: &Ui) -> Stroke {
    Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}
pub fn symbol(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Lucide".into()))
}
pub fn icon(code: &str) -> RichText {
    RichText::new(code).font(symbol(19.))
}
pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size)).strong()
}
pub fn primary(text: impl Into<String>) -> Button<'static> {
    Button::new(title(text, 15.).color(INK))
        .fill(MINT)
        .stroke(Stroke::NONE)
        .min_size(vec2(0., 36.))
}
pub fn action(code: &str, text: impl Into<String>) -> Button<'static> {
    Button::new((icon(code).color(INK), title(text, 15.).color(INK)))
        .fill(MINT)
        .stroke(Stroke::NONE)
        .min_size(vec2(0., 38.))
}
pub fn outline(ui: &Ui) -> Stroke {
    Stroke::new(
        1.,
        if ui.visuals().dark_mode {
            Color32::from_rgb(121, 139, 160)
        } else {
            Color32::from_rgb(115, 132, 147)
        },
    )
}
pub fn ghost(code: &str) -> Button<'static> {
    Button::new(icon(code))
        .frame(false)
        .min_size(vec2(32., 32.))
}
pub fn area(r: Rect, x: f32, w: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(x, 0.), vec2(w.max(1.), r.height()))
}
pub fn text(ui: &Ui, r: Rect, s: &str, font: FontId, color: Color32, align: Align) {
    if r.width() < 1. || !ui.is_rect_visible(r) {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(s.into(), font, color);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = Align2([align, Align::Center]).align_size_within_rect(galley.size(), r);
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .galley(at.min, galley, color);
}
pub fn glyph(ui: &Ui, r: Rect, code: &str, size: f32, color: Color32) {
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, code, symbol(size), color);
}
pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts(crisp()));
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        let dark = v.dark_mode;
        if dark {
            // egui thickens light-on-dark text with `2c - c²`, which smears bold text and
            // the dark labels on mint buttons; a milder boost keeps body text's weight.
            v.text_options.color_transfer_function = epaint::FontColorTransferFunction::Gamma(0.75);
        }
        let color = |a: [u8; 3], b: [u8; 3]| {
            let [r, g, b] = if dark { a } else { b };
            Color32::from_rgb(r, g, b)
        };
        v.extreme_bg_color = color([12, 18, 27], [255, 255, 255]);
        v.panel_fill = color([16, 23, 34], [242, 246, 250]);
        v.window_fill = v.panel_fill;
        v.faint_bg_color = color([21, 31, 44], [231, 238, 245]);
        v.override_text_color = Some(color([232, 239, 249], [26, 39, 55]));
        v.weak_text_color = Some(color([164, 183, 206], [73, 94, 115]));
        v.selection.bg_fill = color([24, 66, 68], [198, 239, 228]);
        // Whole-pixel strokes: egui offsets a frame's margin by its stroke width, rounded
        // to whole pixels, so a fractional width moves the layout on hover or focus.
        v.selection.stroke = Stroke::new(2., color([108, 246, 210], [10, 115, 91]));
        v.error_fg_color = color([255, 142, 135], [175, 38, 33]);
        v.warn_fg_color = color([255, 198, 85], [138, 76, 6]);
        v.hyperlink_color = color([100, 239, 206], [12, 103, 84]);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1., color([49, 64, 82], [196, 208, 220]));
        v.widgets.inactive.weak_bg_fill = color([27, 38, 52], [228, 236, 243]);
        v.widgets.inactive.bg_stroke = Stroke::new(1., color([73, 90, 110], [170, 187, 203]));
        v.widgets.hovered.weak_bg_fill = color([37, 54, 71], [213, 227, 236]);
        v.widgets.hovered.bg_stroke = Stroke::new(1., v.selection.stroke.color);
        v.widgets.active.weak_bg_fill = v.selection.bg_fill;
        v.widgets.active.bg_stroke = Stroke::new(1., v.selection.stroke.color);
        // Window title bars and open drop-downs use the panel tint, not egui's grey.
        v.widgets.open.weak_bg_fill = v.faint_bg_color;
        style.spacing.window_margin = Margin::same(16);
        style.spacing.item_spacing = vec2(9., 8.);
        style.spacing.button_padding = vec2(11., 6.);
        style.spacing.interact_size.y = 28.;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        style.text_styles.insert(TextStyle::Heading, bold(19.));
    });
}

/// Lets the hinter fit stems to whole pixels horizontally too; egui's default
/// only fits vertically, which leaves vertical stems soft on 1080p and 1440p screens.
fn crisp() -> FontTweak {
    FontTweak {
        hinting_target: epaint::text::HintingTarget::Smooth(epaint::text::SmoothHinting {
            light: false,
            symmetric_rendering: false,
            preserve_linear_metrics: false,
        }),
        ..FontTweak::default()
    }
}

fn fonts(tweak: FontTweak) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        (
            "Regular",
            include_bytes!("../packaging/fonts/OpenSans-Regular.ttf").as_slice(),
        ),
        (
            "Bold",
            include_bytes!("../packaging/fonts/OpenSans-Bold.ttf").as_slice(),
        ),
        (
            "Lucide",
            include_bytes!("../packaging/fonts/Lucide.ttf").as_slice(),
        ),
    ] {
        fonts.font_data.insert(
            name.into(),
            FontData::from_static(data).tweak(tweak.clone()).into(),
        );
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        fallback.insert(0, name.into());
        let family = if name == "Regular" {
            FontFamily::Proportional
        } else {
            FontFamily::Name(name.into())
        };
        fonts.families.insert(family, fallback);
    }
    fonts
}

pub fn rotated(ui: &Ui, center: Pos2, label: &str, font: FontId, color: Color32, angle: f32) {
    let galley = ui.painter().layout_no_wrap(label.into(), font, color);
    let pivot = ink_center(&galley);
    // TextShape rotates around its top-left corner; place it so the pivot lands
    // on `center` at every angle.
    let at = center - emath::Rot2::from_angle(angle) * pivot.to_vec2();
    ui.painter()
        .add(epaint::TextShape::new(at, galley, color).with_angle(angle));
}

/// The middle of the first glyph's ink, relative to the galley. An icon glyph
/// doesn't sit in the middle of its line height, so spinning around the text
/// box's centre makes it wobble up and down.
fn ink_center(galley: &Galley) -> Pos2 {
    galley
        .rows
        .first()
        .and_then(|placed| {
            let glyph = placed.row.glyphs.first()?;
            let min = placed.pos + glyph.pos.to_vec2() + glyph.uv_rect.offset;
            Some(Rect::from_min_size(min, glyph.uv_rect.size).center())
        })
        .unwrap_or_else(|| galley.rect.center())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Renders the title and the Scrape button's text offscreen with a tiny
    /// software rasterizer, for comparing text options without a display.
    /// `RETROLOOM_TEXT_SAMPLES=/some/folder cargo test text_rendering_samples -- --ignored`
    #[test]
    #[ignore = "writes PNG samples; set RETROLOOM_TEXT_SAMPLES to a folder"]
    fn text_rendering_samples() {
        let out = std::path::PathBuf::from(std::env::var("RETROLOOM_TEXT_SAMPLES").unwrap());
        let variants: [(&str, bool); 2] = [("egui default", true), ("retroloom", false)];
        for ppp in [1.0f32, 1.25] {
            let rows: Vec<_> = variants
                .iter()
                .map(|(_, plain)| render(ppp, *plain))
                .collect();
            let scale = 4;
            let (w, h) = (rows[0].width(), rows[0].height());
            let mut sheet = image::RgbaImage::new(w * scale, h * scale * rows.len() as u32);
            for (n, row) in rows.iter().enumerate() {
                for (x, y, p) in row.enumerate_pixels() {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            sheet.put_pixel(x * scale + dx, (n as u32 * h + y) * scale + dy, *p);
                        }
                    }
                }
                row.save(out.join(format!("{}-{ppp}.png", variants[n].0)))
                    .unwrap();
            }
            sheet.save(out.join(format!("sheet-{ppp}.png"))).unwrap();
        }
    }

    /// `plain` puts back egui's own text options and hinting, for comparison.
    fn render(ppp: f32, plain: bool) -> image::RgbaImage {
        let ctx = Context::default();
        ctx.set_theme(Theme::Dark);
        install(&ctx);
        if plain {
            ctx.set_fonts(fonts(FontTweak::default()));
            ctx.all_styles_mut(|s| s.visuals.text_options = Visuals::dark().text_options);
        }
        ctx.set_pixels_per_point(ppp);
        let size = vec2(330., 80.);
        let mut textures = std::collections::HashMap::new();
        let mut last = None;
        for _ in 0..3 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0., ui.visuals().panel_fill);
                ui.horizontal(|ui| {
                    ui.label(title("Retroloom", 21.));
                    ui.add_space(16.);
                    ui.add(action(crate::icons::DOWNLOAD, "Scrape 10 games"));
                });
                ui.horizontal(|ui| {
                    ui.label("Super Metroid (Japan, USA)");
                    ui.weak("Nintendo · 1994");
                });
            });
            for (id, deltas) in output.textures_delta.set.drain() {
                for delta in deltas {
                    let ImageData::Color(image) = &delta.image;
                    match delta.pos {
                        None => {
                            textures.insert(id, (**image).clone());
                        }
                        Some([x, y]) => {
                            let target: &mut ColorImage = textures.get_mut(&id).unwrap();
                            for row in 0..image.height() {
                                for col in 0..image.width() {
                                    target[(x + col, y + row)] = image[(col, row)];
                                }
                            }
                        }
                    }
                }
            }
            output.textures_delta.clear();
            last = Some(output);
        }
        let output = last.unwrap();
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let (w, h) = ((size.x * ppp).round() as u32, (size.y * ppp).round() as u32);
        let mut pixels = vec![[0f32; 4]; (w * h) as usize];
        let edge =
            |a: Vec2, b: Vec2, c: Vec2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        for primitive in primitives {
            let epaint::Primitive::Mesh(mesh) = primitive.primitive else {
                continue;
            };
            let texture = &textures[&mesh.texture_id];
            let clip = primitive.clip_rect;
            for tri in mesh.indices.chunks(3) {
                let v = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
                let p = v.map(|v| v.pos.to_vec2() * ppp);
                let area = edge(p[0], p[1], p[2]);
                if area.abs() < 1e-6 {
                    continue;
                }
                let lo = p
                    .iter()
                    .fold(vec2(f32::MAX, f32::MAX), |m, q| m.min(*q))
                    .max(clip.min.to_vec2() * ppp);
                let hi = p
                    .iter()
                    .fold(vec2(f32::MIN, f32::MIN), |m, q| m.max(*q))
                    .min(clip.max.to_vec2() * ppp);
                for y in (lo.y.floor().max(0.) as u32)..(hi.y.ceil().min(h as f32) as u32) {
                    for x in (lo.x.floor().max(0.) as u32)..(hi.x.ceil().min(w as f32) as u32) {
                        let c = vec2(x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = edge(p[1], p[2], c) / area;
                        let w1 = edge(p[2], p[0], c) / area;
                        let w2 = 1. - w0 - w1;
                        if w0 < 0. || w1 < 0. || w2 < 0. {
                            continue;
                        }
                        let uv = v[0].uv.to_vec2() * w0
                            + v[1].uv.to_vec2() * w1
                            + v[2].uv.to_vec2() * w2;
                        let tx =
                            ((uv.x * texture.width() as f32) as usize).min(texture.width() - 1);
                        let ty =
                            ((uv.y * texture.height() as f32) as usize).min(texture.height() - 1);
                        let sample = texture[(tx, ty)].to_array();
                        let dst = &mut pixels[(y * w + x) as usize];
                        let mut src = [0f32; 4];
                        for k in 0..4 {
                            let color = v[0].color.to_array()[k] as f32 * w0
                                + v[1].color.to_array()[k] as f32 * w1
                                + v[2].color.to_array()[k] as f32 * w2;
                            src[k] = color / 255. * sample[k] as f32 / 255.;
                        }
                        for k in 0..4 {
                            dst[k] = src[k] + dst[k] * (1. - src[3]);
                        }
                    }
                }
            }
        }
        image::RgbaImage::from_fn(w, h, |x, y| {
            let p = pixels[(y * w + x) as usize];
            image::Rgba([
                (p[0] * 255.).round() as u8,
                (p[1] * 255.).round() as u8,
                (p[2] * 255.).round() as u8,
                255,
            ])
        })
    }

    /// The refresh icon spins in place: its ink centre is the pivot, and it
    /// isn't the text box's centre (which is what made it wobble).
    #[test]
    fn spinning_icons_turn_around_their_ink() {
        let ctx = Context::default();
        install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let galley = ui.painter().layout_no_wrap(
                crate::icons::REFRESH_CW.into(),
                symbol(19.),
                Color32::WHITE,
            );
            let glyph = &galley.rows[0].row.glyphs[0];
            assert!(glyph.uv_rect.size.y > 0., "the icon font is loaded");
            let ink = ink_center(&galley);
            let ink_rect = Rect::from_center_size(ink, glyph.uv_rect.size);
            assert!(galley.rect.contains_rect(ink_rect.shrink(0.5)));
            assert!(
                (ink - galley.rect.center()).length() > 0.5,
                "the old pivot was off-centre"
            );
        });
        output.textures_delta.clear();
    }

    /// Hover, press and focus must not change how much room a button or text field
    /// takes, or the rows around it move by a pixel.
    #[test]
    fn interaction_states_keep_widget_sizes() {
        let ctx = Context::default();
        for theme in [Theme::Dark, Theme::Light] {
            ctx.set_theme(theme);
            install(&ctx);
            let style = ctx.global_style();
            let w = &style.visuals.widgets;
            let room = |stroke: Stroke, expansion: f32| {
                Frame::new()
                    .inner_margin(style.spacing.button_padding)
                    .apply_stroke_and_expansion_without_layout_shift(stroke, expansion)
                    .total_margin()
            };
            let idle = room(w.inactive.bg_stroke, w.inactive.expansion);
            for (state, visuals) in [
                ("hovered", w.hovered),
                ("pressed", w.active),
                ("open", w.open),
            ] {
                assert_eq!(
                    room(visuals.bg_stroke, visuals.expansion),
                    idle,
                    "{state} {theme:?}"
                );
            }
            // A focused text field uses the selection stroke.
            assert_eq!(
                room(style.visuals.selection.stroke, w.active.expansion),
                idle
            );
        }
    }
}

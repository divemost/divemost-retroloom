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
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data).into());
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        fallback.insert(0, name.into());
        let family = if name == "Regular" {
            FontFamily::Proportional
        } else {
            FontFamily::Name(name.into())
        };
        fonts.families.insert(family, fallback);
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        let dark = v.dark_mode;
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

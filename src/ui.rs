//! Fonts, styling and small drawing helpers.
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, TextStyle};
use std::sync::Arc;

pub const FONTS: [&str; 7] = ["Noto Serif", "Newsreader", "Lora", "Inter", "DM Sans", "DM Mono", "My own font"];

pub fn family(name: &str) -> FontFamily { FontFamily::Name(name.into()) }
pub fn reading(index: usize, size: f32) -> FontId { FontId::new(size, family(FONTS[index.min(FONTS.len() - 1)])) }

pub fn install_fonts(ctx: &egui::Context, custom: &str) {
    let mut f = FontDefinitions::default();
    let fallback = f.families[&FontFamily::Proportional].clone();
    let own = std::fs::read(custom).ok().filter(|b| ab_glyph::FontRef::try_from_slice(b).is_ok());
    let list: [(&str, &[u8]); 7] = [
        ("Noto Serif", include_bytes!("../fonts/NotoSerif.ttf")), ("Newsreader", include_bytes!("../fonts/Newsreader.ttf")),
        ("Lora", include_bytes!("../fonts/Lora.ttf")), ("Inter", include_bytes!("../fonts/Inter.ttf")),
        ("DM Sans", include_bytes!("../fonts/DMSans.ttf")), ("DM Mono", include_bytes!("../fonts/DMMono-Regular.ttf")),
        ("italic", include_bytes!("../fonts/NotoSerif-Italic.ttf")),
    ];
    for (name, bytes) in list {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        f.families.insert(family(name), std::iter::once(name.to_owned()).chain(fallback.clone()).collect());
    }
    let own_name = if let Some(bytes) = own {
        f.font_data.insert("own".into(), Arc::new(FontData::from_owned(bytes)));
        "own"
    } else { "Noto Serif" };
    f.families.insert(family("My own font"), std::iter::once(own_name.to_owned()).chain(fallback.clone()).collect());
    f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "Inter".into());
    f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "DM Mono".into());
    ctx.set_fonts(f);
}

pub fn apply(ctx: &egui::Context, bg: Color32, text: Color32, accent: Color32, light: bool) {
    let mut style = (*ctx.style()).clone();
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = bg;
    v.window_fill = bg;
    v.override_text_color = Some(text);
    v.selection.bg_fill = accent.gamma_multiply(0.25);
    v.window_corner_radius = 14.into();
    let line = text.gamma_multiply(0.14);
    for (w, fill, stroke, grow) in [(&mut v.widgets.inactive, 0.03, line, 0.0), (&mut v.widgets.hovered, 0.10, accent, 2.0), (&mut v.widgets.active, 0.18, accent, 0.0), (&mut v.widgets.open, 0.10, accent, 0.0)] {
        w.corner_radius = 8.into();
        w.weak_bg_fill = text.gamma_multiply(fill);
        w.bg_fill = text.gamma_multiply(fill + 0.05);
        w.bg_stroke = egui::Stroke::new(1.0_f32, stroke);
        w.expansion = grow;
    }
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, line);
    style.visuals = v;
    style.animation_time = 0.18;
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.slider_width = 190.0;
    for (s, size) in [(TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Small, 12.0), (TextStyle::Heading, 22.0)] {
        style.text_styles.insert(s, FontId::proportional(size));
    }
    ctx.set_style(style);
}

pub fn eyebrow(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).monospace().size(11.0).extra_letter_spacing(1.5).color(color));
}
pub fn serif(text: impl Into<String>, size: f32) -> RichText { RichText::new(text).family(family("Noto Serif")).size(size) }
pub fn metric(ui: &mut egui::Ui, value: String, label: &str, dim: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(value).monospace().size(26.0));
        eyebrow(ui, label, dim);
    });
    ui.add_space(18.0);
}
pub fn pace_name(rate: f32) -> &'static str {
    match rate { r if r < 0.75 => "Slow", r if r < 0.95 => "Gentle", r if r < 1.1 => "Natural", r if r < 1.4 => "Quick", r if r < 1.9 => "Fast", _ => "Very fast" }
}
pub fn nice(title: &str) -> String {
    title.replace("OceanofPDF.com", "").replace('_', " ").trim_matches([' ', '-']).to_owned()
}

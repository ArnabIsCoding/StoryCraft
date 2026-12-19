//! Colour tokens for the light and dark themes (our own palette).

use egui::{Color32, FontId, RichText, Stroke, Visuals, vec2};

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("inter-semibold".into()))
}

pub fn label(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(semibold(size))
}

pub fn style(style: &mut egui::Style) {
    use egui::TextStyle;
    style.text_styles.insert(TextStyle::Heading, semibold(16.));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.));
    style.spacing.interact_size = vec2(40., 27.);
    style.spacing.item_spacing = vec2(8., 5.);
    style.spacing.button_padding = vec2(8., 5.);
    style.spacing.icon_spacing = 6.;
}

#[derive(Clone, Copy)]
pub struct Tokens {
    pub dark: bool,
    /// Menu bar, toolbar, status bar.
    pub chrome: Color32,
    pub chrome_line: Color32,
    /// Sidebars.
    pub panel: Color32,
    /// The desk behind the pages.
    pub desk: Color32,
    pub paper: Color32,
    pub paper_edge: Color32,
    pub ink: Color32,
    /// Page numbers, (MORE), scene numbers.
    pub ink_soft: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub caret: Color32,
    pub card: Color32,
    pub card_band: [Color32; 4],
}

impl Tokens {
    pub fn get(dark: bool) -> Tokens {
        if dark {
            Tokens {
                dark,
                chrome: Color32::from_rgb(28, 28, 30),
                chrome_line: Color32::from_rgb(61, 61, 65),
                panel: Color32::from_rgb(39, 39, 42),
                desk: Color32::from_rgb(28, 28, 30),
                paper: Color32::from_rgb(252, 251, 249),
                paper_edge: Color32::from_rgb(70, 70, 76),
                ink: Color32::from_rgb(32, 32, 38),
                ink_soft: Color32::from_rgb(98, 98, 108),
                text: Color32::from_rgb(244, 244, 246),
                text_soft: Color32::from_rgb(177, 177, 186),
                accent: Color32::from_rgb(187, 165, 255),
                selection: Color32::from_rgba_unmultiplied(146, 102, 234, 72),
                caret: Color32::from_rgb(110, 63, 199),
                card: Color32::from_rgb(46, 46, 50),
                card_band: [
                    Color32::from_rgb(0x55, 0x6c, 0xd6),
                    Color32::from_rgb(0x3f, 0x9c, 0x8a),
                    Color32::from_rgb(0xc0, 0x84, 0x3c),
                    Color32::from_rgb(0xa8, 0x5c, 0x9a),
                ],
            }
        } else {
            Tokens {
                dark,
                chrome: Color32::from_rgb(0xf3, 0xf3, 0xf5),
                chrome_line: Color32::from_rgb(0xd8, 0xd9, 0xde),
                panel: Color32::from_rgb(0xfa, 0xfa, 0xfb),
                desk: Color32::from_rgb(0xdc, 0xde, 0xe3),
                paper: Color32::WHITE,
                paper_edge: Color32::from_rgb(0xc9, 0xcc, 0xd3),
                ink: Color32::from_rgb(0x16, 0x16, 0x18),
                ink_soft: Color32::from_rgb(0x70, 0x73, 0x7c),
                text: Color32::from_rgb(0x1e, 0x20, 0x26),
                text_soft: Color32::from_rgb(0x6b, 0x6f, 0x7a),
                accent: Color32::from_rgb(0x3b, 0x5b, 0xdb),
                selection: Color32::from_rgba_unmultiplied(0x3b, 0x5b, 0xdb, 56),
                caret: Color32::from_rgb(0x2b, 0x47, 0xb5),
                card: Color32::WHITE,
                card_band: [
                    Color32::from_rgb(0x4c, 0x6e, 0xf5),
                    Color32::from_rgb(0x2f, 0x9e, 0x86),
                    Color32::from_rgb(0xe0, 0x8e, 0x2b),
                    Color32::from_rgb(0xb5, 0x4f, 0xa6),
                ],
            }
        }
    }

    /// egui visuals in our colours.
    pub fn visuals(&self) -> Visuals {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        v.panel_fill = self.chrome;
        v.window_fill = self.panel;
        v.extreme_bg_color = if self.dark { Color32::from_rgb(0x17, 0x19, 0x1d) } else { Color32::WHITE };
        v.selection.bg_fill = if self.dark { Color32::from_rgb(72, 61, 96) } else { self.accent };
        v.selection.stroke.color = Color32::WHITE;
        v.hyperlink_color = self.accent;
        v.widgets.noninteractive.bg_stroke.color = self.chrome_line;
        v.widgets.inactive.bg_fill = self.card;
        v.widgets.inactive.weak_bg_fill = self.panel;
        v.widgets.inactive.bg_stroke = Stroke::new(1., self.chrome_line);
        v.widgets.inactive.fg_stroke.color = self.text_soft;
        v.widgets.hovered.weak_bg_fill = self.card.lerp_to_gamma(self.accent, 0.08);
        v.widgets.hovered.bg_fill = v.widgets.hovered.weak_bg_fill;
        v.widgets.hovered.bg_stroke = Stroke::new(1., self.chrome_line);
        v.widgets.active.bg_fill = self.card.lerp_to_gamma(self.accent, 0.16);
        v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
        for widget in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            widget.corner_radius = 5.into();
            widget.expansion = 0.;
        }
        v.override_text_color = Some(self.text);
        v
    }
}

use eframe::egui::{self, Color32, RichText, Stroke, Theme};

pub struct Palette {
    pub canvas: Color32,
    pub panel: Color32,
    pub control: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub tint: Color32,
    pub danger: Color32,
}

impl Palette {
    pub fn for_theme(theme: Theme) -> Self {
        let rgb = Color32::from_rgb;
        match theme {
            Theme::Light => Self {
                canvas: rgb(246, 248, 251),
                panel: rgb(255, 255, 255),
                control: rgb(239, 243, 247),
                hover: rgb(226, 233, 240),
                line: rgb(212, 221, 229),
                text: rgb(23, 35, 47),
                muted: rgb(80, 97, 115),
                accent: rgb(0, 103, 93),
                on_accent: Color32::WHITE,
                tint: rgb(213, 238, 232),
                danger: rgb(155, 41, 47),
            },
            Theme::Dark => Self {
                canvas: rgb(22, 27, 34),
                panel: rgb(29, 36, 44),
                control: rgb(39, 49, 59),
                hover: rgb(51, 65, 79),
                line: rgb(57, 70, 85),
                text: rgb(232, 240, 249),
                muted: rgb(165, 181, 198),
                accent: rgb(125, 221, 201),
                on_accent: rgb(17, 43, 40),
                tint: rgb(32, 69, 64),
                danger: rgb(255, 163, 167),
            },
        }
    }

    pub fn current(ui: &egui::Ui) -> Self {
        Self::for_theme(ui.ctx().theme())
    }

    pub fn card(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.panel)
            .stroke(Stroke::new(1.0_f32, self.line))
            .corner_radius(10)
            .inner_margin(14)
    }

    pub fn primary<'a>(&self, text: &'a str) -> egui::Button<'a> {
        egui::Button::new(RichText::new(text).color(self.on_accent).strong())
            .fill(self.accent)
            .stroke(Stroke::NONE)
    }
}

pub fn configure(ctx: &egui::Context) {
    for theme in [Theme::Light, Theme::Dark] {
        let palette = Palette::for_theme(theme);
        let mut visuals = match theme {
            Theme::Light => egui::Visuals::light(),
            Theme::Dark => egui::Visuals::dark(),
        };
        visuals.window_fill = palette.panel;
        visuals.window_stroke = Stroke::new(1.0_f32, palette.line);
        visuals.panel_fill = palette.canvas;
        visuals.extreme_bg_color = palette.panel;
        visuals.faint_bg_color = palette.control;
        visuals.weak_text_color = Some(palette.muted);
        visuals.selection.bg_fill = palette.tint;
        visuals.selection.stroke = Stroke::new(1.0_f32, palette.text);
        visuals.widgets.noninteractive.fg_stroke.color = palette.text;
        visuals.widgets.noninteractive.bg_stroke.color = palette.line;
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, palette.control),
            (&mut visuals.widgets.hovered, palette.hover),
            (&mut visuals.widgets.active, palette.tint),
            (&mut visuals.widgets.open, palette.control),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.fg_stroke.color = palette.text;
            widget.bg_stroke.color = palette.line;
            widget.corner_radius = egui::CornerRadius::same(6);
        }
        let mut style = egui::Style {
            visuals,
            ..egui::Style::default()
        };
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(8.0, 5.0);
        ctx.set_style_of(theme, style);
    }
    ctx.set_theme(egui::ThemePreference::System);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_system_theme_changes() {
        let ctx = egui::Context::default();
        configure(&ctx);
        for theme in [Theme::Dark, Theme::Light] {
            let input = egui::RawInput {
                system_theme: Some(theme),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                assert_eq!(ctx.theme(), theme);
                assert_eq!(
                    ctx.style().visuals.panel_fill,
                    Palette::for_theme(theme).canvas
                );
            });
        }
    }
}

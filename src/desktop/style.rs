use eframe::egui::{
    self, Align2, Color32, FontData, FontFamily, FontId, Pos2, Response, RichText, Shape, Stroke,
    Theme, WidgetInfo, WidgetType, vec2,
};
use tagtime::Color;

pub struct Palette {
    pub dark: bool,
    pub canvas: Color32,
    pub sidebar: Color32,
    pub panel: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub dim: Color32,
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
                dark: false,
                canvas: rgb(244, 245, 247),
                sidebar: rgb(250, 250, 251),
                panel: Color32::WHITE,
                hover: rgb(238, 240, 242),
                line: rgb(227, 230, 234),
                text: rgb(22, 25, 29),
                muted: rgb(95, 104, 115),
                dim: rgb(119, 128, 140),
                accent: rgb(14, 122, 107),
                on_accent: Color32::WHITE,
                tint: rgb(226, 241, 238),
                danger: rgb(167, 44, 55),
            },
            Theme::Dark => Self {
                dark: true,
                canvas: rgb(17, 19, 22),
                sidebar: rgb(21, 24, 27),
                panel: rgb(24, 27, 31),
                hover: rgb(34, 38, 43),
                line: rgb(42, 47, 53),
                text: rgb(233, 236, 239),
                muted: rgb(161, 170, 180),
                dim: rgb(135, 145, 157),
                accent: rgb(94, 211, 188),
                on_accent: rgb(17, 37, 33),
                tint: rgb(22, 58, 53),
                danger: rgb(255, 153, 159),
            },
        }
    }

    /// Project and tag colours, lightened in the dark theme so they stay readable.
    pub fn swatch(&self, color: Color) -> Color32 {
        let hex =
            |value: u32| Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8);
        let (light, dark) = match color {
            Color::Blue => (0x2F6FEB, 0x6E9BFF),
            Color::Green => (0x0E9F6E, 0x3DD39C),
            Color::Amber => (0xD97706, 0xF5A524),
            Color::Pink => (0xDB2777, 0xF472B6),
            Color::Violet => (0x7C3AED, 0xA78BFA),
            Color::Teal => (0x0891B2, 0x38C6E0),
            Color::Red => (0xDC2626, 0xF87171),
            Color::Gray => (0x6B7280, 0x9CA3AF),
        };
        hex(if self.dark { dark } else { light })
    }

    pub fn card(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.panel)
            .stroke(Stroke::new(1.0_f32, self.line))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(19, 15))
    }

    pub fn filled<'a>(&self, text: &'a str, fill: Color32, ink: Color32) -> egui::Button<'a> {
        egui::Button::new(semibold(text, 13.0).color(ink))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(8)
    }

    pub fn primary<'a>(&self, text: &'a str) -> egui::Button<'a> {
        self.filled(text, self.accent, self.on_accent)
    }

    pub fn danger_button<'a>(&self, text: &'a str) -> egui::Button<'a> {
        self.filled(text, Color32::from_rgb(167, 44, 55), Color32::WHITE)
    }

    pub fn secondary<'a>(&self, text: &'a str) -> egui::Button<'a> {
        egui::Button::new(RichText::new(text).size(13.0).color(self.text))
            .fill(self.panel)
            .stroke(Stroke::new(1.0_f32, self.line))
            .corner_radius(8)
    }

    /// A frameless text button, for secondary dialog actions such as "Удалить".
    pub fn text_button<'a>(&self, text: &'a str, color: Color32) -> egui::Button<'a> {
        egui::Button::new(RichText::new(text).size(13.0).color(color))
            .frame(false)
            .corner_radius(8)
    }
}

pub fn dot(ui: &egui::Ui, center: Pos2, color: Color32) {
    ui.painter().circle_filled(center, 4.0, color);
}

pub fn semibold_family() -> FontFamily {
    FontFamily::Name("Inter Semibold".into())
}

pub fn semibold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, semibold_family()))
}

pub fn brand(ui: &mut egui::Ui, palette: &Palette) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 3, palette.accent);
        ui.label(semibold("tagtime", 14.0));
    });
}

pub fn icon_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: Icon,
    label: &str,
    enabled: bool,
) -> Response {
    icon_button_revealed(ui, palette, icon, label, enabled, true)
}

pub fn icon_button_revealed(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: Icon,
    label: &str,
    enabled: bool,
    revealed: bool,
) -> Response {
    icon_button_colored(ui, palette, icon, label, enabled, revealed, palette.muted)
}

pub fn icon_button_colored(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: Icon,
    label: &str,
    enabled: bool,
    revealed: bool,
    color: Color32,
) -> Response {
    let response = ui.add_enabled(
        enabled,
        egui::Button::new("")
            .frame(false)
            .min_size(vec2(24.0, 24.0)),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if ui.is_rect_visible(response.rect) && (revealed || response.hovered() || response.has_focus())
    {
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(response.rect, 6, palette.hover);
        }
        icon.paint(
            ui.painter(),
            response.rect.center(),
            if response.enabled() {
                color
            } else {
                palette.dim.gamma_multiply(0.45)
            },
        );
    }
    response.on_hover_text(label)
}

pub fn timer_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    running: bool,
    enabled: bool,
) -> Response {
    let (text, icon, fill, ink) = if running {
        ("Стоп", Icon::Stop, palette.text, palette.canvas)
    } else {
        ("Старт", Icon::Play, palette.accent, palette.on_accent)
    };
    let response = ui.add_enabled(
        enabled,
        palette.filled("", fill, ink).min_size(vec2(90.0, 35.0)),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    if ui.is_rect_visible(response.rect) {
        let painter = ui.painter();
        let center = response.rect.center();
        let ink = if response.enabled() {
            ink
        } else {
            ink.gamma_multiply(0.5)
        };
        icon.paint(painter, center - vec2(23.0, 0.0), ink);
        painter.text(
            center + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            text,
            FontId::new(14.0, semibold_family()),
            ink,
        );
    }
    response
}

#[derive(Clone, Copy)]
pub enum Icon {
    Add,
    Edit,
    Close,
    Hash,
    ChevronDown,
    Leave,
    Refresh,
    Previous,
    Next,
    Play,
    Stop,
    Archive,
    Restore,
}

impl Icon {
    pub fn paint(self, painter: &egui::Painter, center: Pos2, color: Color32) {
        let point = |(x, y)| center + vec2(x, y);
        let stroke = Stroke::new(1.35_f32, color);
        let line = |points: &[(f32, f32)]| {
            painter.add(Shape::line(
                points.iter().copied().map(point).collect(),
                stroke,
            ));
        };
        match self {
            Self::Add => {
                line(&[(-5.0, 0.0), (5.0, 0.0)]);
                line(&[(0.0, -5.0), (0.0, 5.0)]);
            }
            Self::Edit => {
                line(&[
                    (-5.0, 2.0),
                    (2.8, -5.7),
                    (5.6, -2.8),
                    (-2.3, 5.1),
                    (-5.9, 5.9),
                    (-5.0, 2.0),
                ]);
                line(&[(1.2, -4.0), (4.0, -1.2)]);
            }
            Self::Close => {
                line(&[(-4.5, -4.5), (4.5, 4.5)]);
                line(&[(4.5, -4.5), (-4.5, 4.5)]);
            }
            Self::Hash => {
                line(&[(-4.4, -1.6), (4.4, -1.6)]);
                line(&[(-4.4, 1.9), (4.4, 1.9)]);
                line(&[(-0.6, -4.4), (-1.8, 4.4)]);
                line(&[(2.9, -4.4), (1.7, 4.4)]);
            }
            Self::ChevronDown => line(&[(-3.6, -1.6), (0.0, 1.9), (3.6, -1.6)]),
            Self::Leave => {
                line(&[(-0.8, -5.6), (-5.7, -5.6), (-5.7, 5.6), (-0.8, 5.6)]);
                line(&[(-2.1, 0.0), (6.0, 0.0)]);
                line(&[(2.6, -3.5), (6.0, 0.0), (2.6, 3.5)]);
            }
            Self::Refresh => {
                line(&[
                    (4.8, -3.9),
                    (2.2, -5.8),
                    (-1.5, -5.9),
                    (-4.7, -3.9),
                    (-6.0, -0.4),
                    (-5.2, 3.0),
                    (-2.3, 5.5),
                    (1.1, 6.0),
                    (4.3, 4.2),
                    (5.8, 1.2),
                ]);
                line(&[(1.6, -2.6), (5.4, -2.6), (5.4, -6.1)]);
            }
            Self::Previous => line(&[(2.4, -4.7), (-2.5, 0.0), (2.4, 4.7)]),
            Self::Next => line(&[(-2.4, -4.7), (2.5, 0.0), (-2.4, 4.7)]),
            Self::Play => {
                painter.add(Shape::convex_polygon(
                    [(-4.0, -5.8), (5.4, 0.0), (-4.0, 5.8)]
                        .into_iter()
                        .map(point)
                        .collect(),
                    color,
                    Stroke::NONE,
                ));
            }
            Self::Archive => {
                line(&[
                    (-6.0, -5.0),
                    (6.0, -5.0),
                    (6.0, -1.8),
                    (-6.0, -1.8),
                    (-6.0, -5.0),
                ]);
                line(&[(-5.0, -1.8), (-5.0, 5.5), (5.0, 5.5), (5.0, -1.8)]);
                line(&[(-1.8, 1.4), (1.8, 1.4)]);
            }
            Self::Restore => {
                line(&[
                    (-4.8, -3.9),
                    (-2.2, -5.8),
                    (1.5, -5.9),
                    (4.7, -3.9),
                    (6.0, -0.4),
                    (5.2, 3.0),
                    (2.3, 5.5),
                    (-1.1, 6.0),
                    (-4.3, 4.2),
                    (-5.8, 1.2),
                ]);
                line(&[(-1.6, -2.6), (-5.4, -2.6), (-5.4, -6.1)]);
            }
            Self::Stop => {
                painter.rect_filled(
                    egui::Rect::from_center_size(center, vec2(9.0, 9.0)),
                    2,
                    color,
                );
            }
        }
    }
}

pub fn configure(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular = "Inter".to_owned();
    let semibold = "Inter Semibold".to_owned();
    let mono = "JetBrains Mono".to_owned();
    for (name, data) in [
        (
            &regular,
            include_bytes!("../../assets/fonts/Inter-Regular.ttf").as_slice(),
        ),
        (
            &semibold,
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf").as_slice(),
        ),
        (
            &mono,
            include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.clone(), FontData::from_static(data).into());
    }
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, regular);
    let mut semibold_chain = proportional.clone();
    semibold_chain.insert(0, semibold);
    fonts.families.insert(semibold_family(), semibold_chain);
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, mono);
    ctx.set_fonts(fonts);

    for theme in [Theme::Light, Theme::Dark] {
        let palette = Palette::for_theme(theme);
        let mut visuals = match theme {
            Theme::Light => egui::Visuals::light(),
            Theme::Dark => egui::Visuals::dark(),
        };
        visuals.window_fill = palette.panel;
        visuals.window_stroke = Stroke::new(1.0_f32, palette.line);
        visuals.window_corner_radius = egui::CornerRadius::same(12);
        visuals.panel_fill = palette.canvas;
        visuals.extreme_bg_color = palette.panel;
        visuals.faint_bg_color = palette.hover;
        visuals.weak_text_color = Some(palette.muted);
        visuals.selection.bg_fill = palette.tint;
        visuals.selection.stroke = Stroke::new(1.0_f32, palette.text);
        visuals.widgets.noninteractive.fg_stroke.color = palette.text;
        visuals.widgets.noninteractive.bg_stroke.color = palette.line;
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, palette.panel),
            (&mut visuals.widgets.hovered, palette.hover),
            (&mut visuals.widgets.active, palette.tint),
            (&mut visuals.widgets.open, palette.panel),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.fg_stroke.color = palette.text;
            widget.bg_stroke = Stroke::new(1.0_f32, palette.line);
            widget.corner_radius = egui::CornerRadius::same(7);
        }
        let mut style = egui::Style {
            visuals,
            ..egui::Style::default()
        };
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(9.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.0));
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

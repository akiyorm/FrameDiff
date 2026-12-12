use std::sync::Arc;

use egui::epaint::{Mesh, RectShape, Shadow};
use egui::{
    Button, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Painter, Pos2, Rect, RichText, Shape, Stroke, TextStyle, Ui, Visuals, Widget, pos2, vec2,
};

pub const VOID: Color32 = Color32::from_rgb(0x08, 0x09, 0x0A);
pub const CARBON: Color32 = Color32::from_rgb(0x0F, 0x10, 0x11);
pub const OBSIDIAN: Color32 = Color32::from_rgb(0x16, 0x17, 0x18);
pub const GRAPHITE: Color32 = Color32::from_rgb(0x23, 0x25, 0x2A);
pub const SMOKE: Color32 = Color32::from_rgb(0x38, 0x3B, 0x3F);
pub const ASH: Color32 = Color32::from_rgb(0x62, 0x66, 0x6D);
pub const FOG: Color32 = Color32::from_rgb(0x8A, 0x8F, 0x98);
pub const MIST: Color32 = Color32::from_rgb(0xD0, 0xD6, 0xE0);
pub const BONE: Color32 = Color32::from_rgb(0xE5, 0xE5, 0xE6);
pub const PAPER: Color32 = Color32::WHITE;

pub const CONTROL_RADIUS: f32 = 6.0;
pub const CARD_RADIUS: f32 = 12.0;
pub const TAG_RADIUS: f32 = 4.0;
pub const PILL_RADIUS: f32 = 9999.0;
pub const CONTROL_HEIGHT: f32 = 32.0;
pub const GAP: f32 = 6.0;

const INTER_FACES: [(&str, &[u8]); 5] = [
    (
        "Inter-Regular",
        include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    ),
    (
        "Inter-Medium",
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    ),
    (
        "Inter-SemiBold",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    ),
    (
        "InterDisplay-Medium",
        include_bytes!("../assets/fonts/InterDisplay-Medium.ttf"),
    ),
    (
        "InterDisplay-SemiBold",
        include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf"),
    ),
];

fn named_family(name: &'static str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, data) in INTER_FACES {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data));
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, face) in [
        (FontFamily::Proportional, "Inter-Regular"),
        (named_family("Medium"), "Inter-Medium"),
        (named_family("SemiBold"), "Inter-SemiBold"),
        (named_family("Display"), "InterDisplay-Medium"),
        (named_family("Display SemiBold"), "InterDisplay-SemiBold"),
    ] {
        let names = std::iter::once(face.into())
            .chain(fallback.iter().cloned())
            .collect();
        fonts.families.insert(family, names);
    }

    // egui's monospace face has tabular digits without requiring OpenType shaping.
    fonts
        .families
        .get_mut(&FontFamily::Monospace)
        .expect("default monospace family")
        .insert(1, "Inter-Regular".into());
    fonts
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, named_family("Medium"))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, named_family("SemiBold"))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, named_family("Display"))
}

pub fn display_title(size: f32) -> FontId {
    FontId::new(size, named_family("Display SemiBold"))
}

pub fn install(ctx: &Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_fonts(font_definitions());
    let px = Pixels::new(ctx.pixels_per_point());
    let mut visuals = Visuals::dark();
    visuals.panel_fill = CARBON;
    visuals.window_fill = OBSIDIAN;
    visuals.extreme_bg_color = VOID;
    visuals.faint_bg_color = OBSIDIAN;
    visuals.code_bg_color = VOID;
    visuals.hyperlink_color = BONE;
    visuals.warn_fg_color = BONE;
    visuals.error_fg_color = PAPER;
    visuals.window_rounding = CARD_RADIUS.into();
    visuals.menu_rounding = CONTROL_RADIUS.into();
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.window_stroke = px.stroke(SMOKE);
    visuals.text_cursor.stroke = px.stroke(PAPER);
    visuals.selection.bg_fill = OBSIDIAN;
    visuals.selection.stroke = px.stroke(PAPER);
    let widgets = &mut visuals.widgets;
    for (widget, fill, edge, text) in [
        (&mut widgets.noninteractive, CARBON, GRAPHITE, MIST),
        (&mut widgets.inactive, Color32::TRANSPARENT, GRAPHITE, MIST),
        (&mut widgets.hovered, Color32::TRANSPARENT, SMOKE, PAPER),
        (&mut widgets.active, OBSIDIAN, SMOKE, PAPER),
        (&mut widgets.open, OBSIDIAN, SMOKE, PAPER),
    ] {
        widget.bg_fill = if fill == Color32::TRANSPARENT {
            OBSIDIAN
        } else {
            fill
        };
        widget.weak_bg_fill = fill;
        widget.bg_stroke = px.stroke(edge);
        widget.fg_stroke = px.stroke(text);
        widget.rounding = CONTROL_RADIUS.into();
        widget.expansion = 0.0;
    }
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(13.0));
        style.text_styles.insert(TextStyle::Button, medium(13.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(11.0));
        style
            .text_styles
            .insert(TextStyle::Heading, display_title(20.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.0));
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.item_spacing = vec2(GAP, 8.0);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        style.spacing.window_margin = Margin::same(16.0);
        style.spacing.menu_margin = Margin::same(6.0);
    });
}

pub fn update_dpi(ctx: &Context) {
    let pixel = Pixels::new(ctx.pixels_per_point()).one();
    if ctx.style().visuals.window_stroke.width == pixel {
        return;
    }
    ctx.style_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.window_stroke.width = pixel;
        visuals.text_cursor.stroke.width = pixel;
        visuals.selection.stroke.width = pixel;
        let widgets = &mut visuals.widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.bg_stroke.width = pixel;
            widget.fg_stroke.width = pixel;
        }
    });
}

#[derive(Clone, Copy)]
pub struct Pixels(f32);

impl Pixels {
    pub fn new(pixels_per_point: f32) -> Self {
        Self(pixels_per_point)
    }

    pub fn for_painter(painter: &Painter) -> Self {
        Self::new(painter.ctx().pixels_per_point())
    }

    pub fn one(self) -> f32 {
        1.0 / self.0
    }

    pub fn snap(self, value: f32) -> f32 {
        (value * self.0).round() / self.0
    }

    pub fn point(self, point: Pos2) -> Pos2 {
        pos2(self.snap(point.x), self.snap(point.y))
    }

    pub fn rect(self, rect: Rect) -> Rect {
        Rect::from_min_max(self.point(rect.min), self.point(rect.max))
    }

    pub fn stroke(self, color: Color32) -> Stroke {
        Stroke::new(self.one(), color)
    }

    pub fn fill(self, painter: &Painter, rect: Rect, radius: f32, color: Color32) {
        painter.rect_filled(self.rect(rect), radius, color);
    }

    pub fn solid(self, painter: &Painter, rect: Rect, color: Color32) {
        // A pixel-aligned quad needs no feathering along its straight edges.
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(self.rect(rect), color);
        painter.add(Shape::mesh(mesh));
    }

    pub fn outlined(self, rect: Rect, radius: f32, fill: Color32, edge: Color32) -> Shape {
        // Epaint 0.29 draws the outline outside its rectangle. Inset by one physical
        // pixel so the outline's outer edge lands on the snapped layout boundary.
        let outer = self.rect(rect);
        let inner = outer.shrink(self.one());
        if inner.is_positive() {
            Shape::Rect(RectShape::new(
                inner,
                (radius - self.one()).max(0.0),
                fill,
                self.stroke(edge),
            ))
        } else {
            Shape::rect_filled(outer, radius, fill)
        }
    }

    pub fn rule(self, painter: &Painter, rect: Rect, bottom: bool, color: Color32) {
        let rect = self.rect(rect);
        let y = if bottom {
            rect.bottom() - self.one()
        } else {
            rect.top()
        };
        self.solid(
            painter,
            Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), self.one())),
            color,
        );
    }
}

pub fn surface(
    ui: &mut Ui,
    radius: f32,
    fill: Color32,
    edge: Color32,
    padding: Margin,
    contents: impl FnOnce(&mut Ui),
) {
    let painter = ui.painter().clone();
    let background = painter.add(Shape::Noop);
    let area = Frame::none().inner_margin(padding).show(ui, contents);
    let px = Pixels::for_painter(&painter);
    painter.set(
        background,
        px.outlined(area.response.rect, radius, fill, edge),
    );
}

pub struct Control {
    label: RichText,
    width: f32,
    selected: bool,
    primary: bool,
}

pub fn control(label: impl Into<RichText>, width: f32) -> Control {
    Control {
        label: label.into(),
        width,
        selected: false,
        primary: false,
    }
}

impl Control {
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
}

impl Widget for Control {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        let painter = ui.painter().clone();
        let background = painter.add(Shape::Noop);
        let text = if self.primary {
            VOID
        } else if self.selected {
            PAPER
        } else {
            MIST
        };
        let response = ui.add(
            Button::new(self.label.color(text))
                .frame(false)
                .min_size(vec2(self.width, CONTROL_HEIGHT))
                .truncate(),
        );
        let px = Pixels::for_painter(&painter);
        let hover = response.hovered() || response.has_focus();
        let shape = if self.primary {
            Shape::rect_filled(
                px.rect(response.rect),
                CONTROL_RADIUS,
                if response.is_pointer_button_down_on() {
                    MIST
                } else if hover {
                    BONE
                } else {
                    PAPER
                },
            )
        } else {
            let fill = if self.selected {
                OBSIDIAN
            } else {
                Color32::TRANSPARENT
            };
            px.outlined(
                response.rect,
                CONTROL_RADIUS,
                fill,
                if hover || self.selected {
                    SMOKE
                } else {
                    GRAPHITE
                },
            )
        };
        painter.set(background, shape);
        response
    }
}

pub fn selector(
    ui: &mut Ui,
    id: &str,
    width: f32,
    label: &str,
    options: impl FnOnce(&mut Ui),
) -> egui::Response {
    let popup_id = ui.make_persistent_id(id);
    let response = ui.add(control(
        RichText::new(format!("{label} ▾")).font(FontId::monospace(11.0)),
        width,
    ));
    if response.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(popup_id));
    }
    let above_or_below = if response.rect.center().y < ui.ctx().screen_rect().center().y {
        egui::AboveOrBelow::Below
    } else {
        egui::AboveOrBelow::Above
    };
    egui::popup::popup_above_or_below_widget(
        ui,
        popup_id,
        &response,
        above_or_below,
        egui::PopupCloseBehavior::CloseOnClick,
        options,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_uses_the_design_palette_and_no_shadows() {
        let palette = [
            VOID, CARBON, OBSIDIAN, GRAPHITE, SMOKE, ASH, FOG, MIST, BONE, PAPER,
        ];
        assert_eq!(
            palette.map(|color| color.to_array()),
            [
                [0x08, 0x09, 0x0a, 255],
                [0x0f, 0x10, 0x11, 255],
                [0x16, 0x17, 0x18, 255],
                [0x23, 0x25, 0x2a, 255],
                [0x38, 0x3b, 0x3f, 255],
                [0x62, 0x66, 0x6d, 255],
                [0x8a, 0x8f, 0x98, 255],
                [0xd0, 0xd6, 0xe0, 255],
                [0xe5, 0xe5, 0xe6, 255],
                [255, 255, 255, 255],
            ]
        );
        let ctx = Context::default();
        ctx.set_theme(egui::Theme::Light);
        install(&ctx);
        let style = ctx.style();
        let visuals = &style.visuals;
        assert!(visuals.dark_mode);
        assert_eq!(visuals.panel_fill, CARBON);
        assert_eq!(visuals.window_fill, OBSIDIAN);
        assert_eq!(visuals.extreme_bg_color, VOID);
        assert_eq!(visuals.window_shadow, Shadow::NONE);
        assert_eq!(visuals.popup_shadow, Shadow::NONE);
        assert_eq!(visuals.widgets.inactive.bg_stroke.color, GRAPHITE);
        assert_eq!(visuals.widgets.hovered.bg_stroke.color, SMOKE);
        assert_eq!(visuals.widgets.active.fg_stroke.color, PAPER);
    }

    #[test]
    fn font_roles_use_the_embedded_faces_and_monospace_digits_are_tabular() {
        let fonts = font_definitions();
        for ((name, bytes), family) in INTER_FACES.into_iter().zip([
            FontFamily::Proportional,
            medium(13.0).family,
            semibold(14.0).family,
            display(26.0).family,
            display_title(20.0).family,
        ]) {
            assert_eq!(fonts.font_data[name].font.as_ref(), bytes);
            assert_eq!(fonts.families[&family][0], name);
        }
        let ctx = Context::default();
        install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let width = |value: &str| {
                painter
                    .layout_no_wrap(value.into(), FontId::monospace(12.0), BONE)
                    .size()
                    .x
            };
            for digit in '1'..='9' {
                assert_eq!(width(&format!("{digit}:{digit}{digit}")), width("0:00"));
            }
        });
    }

    #[test]
    fn hairlines_snap_to_one_physical_pixel_at_every_target_scale() {
        fn near(actual: f32, expected: f32) {
            assert!((actual - expected).abs() < 0.0001, "{actual} != {expected}");
        }

        let ctx = Context::default();
        install(&ctx);
        let bounds = Rect::from_min_max(pos2(2.24, 3.52), pos2(58.71, 45.94));
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            ctx.set_pixels_per_point(scale);
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                update_dpi(ctx);
                near(ctx.style().visuals.window_stroke.width * scale, 1.0);
                let painter = ctx.layer_painter(egui::LayerId::background());
                let px = Pixels::for_painter(&painter);
                let Shape::Rect(shape) = px.outlined(bounds, CONTROL_RADIUS, CARBON, GRAPHITE)
                else {
                    panic!("control outline should be a rounded rectangle");
                };
                near(shape.stroke.width * scale, 1.0);
                let outer = shape.rect.expand(shape.stroke.width);
                for (coordinate, source) in [
                    (outer.left(), bounds.left()),
                    (outer.top(), bounds.top()),
                    (outer.right(), bounds.right()),
                    (outer.bottom(), bounds.bottom()),
                ] {
                    near(coordinate * scale, (source * scale).round());
                }
                px.rule(&painter, bounds, true, GRAPHITE);
            });
            let rail = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                    _ => None,
                })
                .expect("aligned rule mesh");
            near(rail.height() * scale, 1.0);
            near(rail.bottom() * scale, (bounds.bottom() * scale).round());
        }
    }
}

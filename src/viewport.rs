use egui::{
    Color32, ColorImage, Context, Pos2, Rect, TextureFilter, TextureHandle, TextureOptions, Vec2,
    vec2,
};

const FRAME_CENTER: Vec2 = vec2(0.5, 0.5);
const MIN_SCALE: f32 = 0.1;
const MAX_SCALE: f32 = 10.0;
pub const GRID_SIZES: [[usize; 2]; 3] = [[640, 360], [480, 480], [360, 540]];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Auto,
    Nearest,
    Linear,
}

impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Nearest => "Nearest",
            Self::Linear => "Linear",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Nearest,
            Self::Nearest => Self::Linear,
            Self::Linear => Self::Auto,
        }
    }

    pub fn at(self, scale: f32) -> TextureFilter {
        match self {
            Self::Auto if scale >= 1.0 => TextureFilter::Nearest,
            Self::Nearest => TextureFilter::Nearest,
            _ => TextureFilter::Linear,
        }
    }
}

pub struct View {
    center: Vec2,
    scale: Option<f32>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            center: FRAME_CENTER,
            scale: None,
        }
    }
}

impl View {
    pub fn preset(&self) -> Option<f32> {
        self.scale
    }

    pub fn set_preset(&mut self, scale: Option<f32>) {
        if scale.is_none() {
            *self = Self::default();
        } else {
            self.scale = scale;
        }
    }

    pub fn pixel_scale(&self, pane: Rect, source_size: Vec2, pixels_per_point: f32) -> f32 {
        self.scale.unwrap_or_else(|| {
            (pane.width() / source_size.x).min(pane.height() / source_size.y) * pixels_per_point
        })
    }

    pub fn frame(&self, pane: Rect, source_size: Vec2, pixels_per_point: f32) -> Rect {
        let size = self.frame_size(pane, source_size, pixels_per_point);
        let center = self.center_for(pane, size);
        Rect::from_min_size(pane.center() - center * size, size)
    }

    pub fn zoom_at(
        &mut self,
        pane: Rect,
        source_size: Vec2,
        pixels_per_point: f32,
        cursor: Pos2,
        factor: f32,
    ) {
        let scale = self.pixel_scale(pane, source_size, pixels_per_point);
        let next_scale = (scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        if next_scale == scale {
            return;
        }
        let frame = self.frame(pane, source_size, pixels_per_point);
        let anchor = ((cursor - frame.min) / frame.size()).clamp(Vec2::ZERO, Vec2::splat(1.0));
        self.scale = Some(next_scale);
        let offset =
            (cursor - pane.center()) / self.frame_size(pane, source_size, pixels_per_point);
        self.center = (anchor - offset).clamp(Vec2::ZERO, Vec2::splat(1.0));
    }

    pub fn pan(&mut self, pane: Rect, source_size: Vec2, pixels_per_point: f32, delta: Vec2) {
        let size = self.frame_size(pane, source_size, pixels_per_point);
        let center = self.center_for(pane, size);
        let next = (center - delta / size).clamp(Vec2::ZERO, Vec2::splat(1.0));
        if delta.x != 0.0 && size.x > pane.width() {
            self.center.x = next.x;
        }
        if delta.y != 0.0 && size.y > pane.height() {
            self.center.y = next.y;
        }
    }

    fn frame_size(&self, pane: Rect, source_size: Vec2, pixels_per_point: f32) -> Vec2 {
        source_size * (self.pixel_scale(pane, source_size, pixels_per_point) / pixels_per_point)
    }

    fn center_for(&self, pane: Rect, frame_size: Vec2) -> Vec2 {
        // A fitting axis is centered. An overflowing axis stays between the media edges.
        let half_view = (pane.size() / frame_size * 0.5).min(FRAME_CENTER);
        self.center.clamp(half_view, Vec2::splat(1.0) - half_view)
    }
}

pub fn load_grid(ctx: &Context, grid: usize, filter: TextureOptions) -> TextureHandle {
    let [width, height] = GRID_SIZES[grid];
    let mut image = ColorImage::new([width, height], Color32::BLACK);
    for y in 0..height {
        for x in 0..width {
            image[(x, y)] = grid_pixel(x, y, width, height);
        }
    }
    ctx.load_texture(format!("test-grid-{width}x{height}"), image, filter)
}

fn grid_pixel(x: usize, y: usize, width: usize, height: usize) -> Color32 {
    let offset_x = x.abs_diff(width / 4);
    let offset_y = y.abs_diff(height * 3 / 4);

    if offset_x < 12 && offset_y < 12 {
        return if (x + y).is_multiple_of(2) {
            Color32::from_gray(222)
        } else {
            Color32::from_gray(30)
        };
    }

    if x < 2 || y < 2 || x + 2 >= width || y + 2 >= height {
        return Color32::from_rgb(105, 126, 154);
    }
    if x == width / 2 || y == height / 2 {
        return Color32::from_rgb(116, 193, 214);
    }
    if x * 8 % width < 8 || y * 8 % height < 8 {
        return Color32::from_rgb(69, 89, 113);
    }

    let shade = if (x * 8 / width + y * 8 / height).is_multiple_of(2) {
        7
    } else {
        0
    };
    let [r, g, b] = match (x >= width / 2, y >= height / 2) {
        (false, false) => [27, 40, 59],
        (true, false) => [24, 49, 55],
        (false, true) => [42, 38, 61],
        (true, true) => [47, 42, 50],
    };
    Color32::from_rgb(r + shade, g + shade, b + shade)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn assert_close(actual: Vec2, expected: Vec2) {
        assert!(
            (actual - expected).length() < 0.0001,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn zoom_keeps_the_normalized_point_under_the_cursor() {
        let pane = Rect::from_min_size(pos2(25.0, 60.0), vec2(600.0, 300.0));
        let source = vec2(360.0, 540.0);
        let cursor = pos2(340.0, 160.0);
        let mut view = View::default();
        view.set_preset(Some(2.0));
        let before = view.frame(pane, source, 1.0);

        view.zoom_at(pane, source, 1.0, cursor, 2.0);

        let after = view.frame(pane, source, 1.0);
        assert_close(
            (cursor - after.min) / after.size(),
            (cursor - before.min) / before.size(),
        );
    }

    #[test]
    fn dragging_one_pane_moves_both_panes_to_the_same_normalized_center() {
        let wide = Rect::from_min_size(pos2(0.0, 20.0), vec2(480.0, 320.0));
        let tall = Rect::from_min_size(pos2(800.0, 0.0), vec2(280.0, 560.0));
        let wide_source = vec2(640.0, 360.0);
        let tall_source = vec2(360.0, 540.0);
        let mut view = View::default();
        view.set_preset(Some(2.0));
        let drag = vec2(128.0, -72.0);
        let before = view.frame(wide, wide_source, 1.0);

        view.pan(wide, wide_source, 1.0, drag);

        let wide_frame = view.frame(wide, wide_source, 1.0);
        let tall_frame = view.frame(tall, tall_source, 1.0);
        assert_close(wide_frame.min - before.min, drag);
        assert_close(
            (wide.center() - wide_frame.min) / wide_frame.size(),
            vec2(0.4, 0.6),
        );
        assert_close(
            (tall.center() - tall_frame.min) / tall_frame.size(),
            vec2(0.4, 0.6),
        );

        view.set_preset(None);
        assert_close(
            view.frame(wide, wide_source, 1.0).center() - wide.center(),
            Vec2::ZERO,
        );
        assert_close(
            view.frame(wide, wide_source, 1.0).size(),
            vec2(480.0, 270.0),
        );
    }

    #[test]
    fn auto_filter_uses_physical_pixel_scale() {
        let view = View::default();
        let pane = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0));
        let source = vec2(400.0, 200.0);
        assert_eq!(
            Filter::Auto.at(view.pixel_scale(pane, source, 1.0)),
            TextureFilter::Linear
        );
        assert_eq!(
            Filter::Auto.at(view.pixel_scale(pane, source, 2.0)),
            TextureFilter::Nearest
        );
    }
}

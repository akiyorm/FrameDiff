use std::{
    borrow::Cow,
    ffi::OsString,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::glow;
use egui::{
    Align, Align2, Button, CentralPanel, Color32, Context, Event, FontId, Frame, Id, Key, LayerId,
    Layout, Margin, Order, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TextureFilter, TextureHandle, TextureOptions, TopBottomPanel, Ui, UiBuilder, Vec2, pos2, vec2,
};

#[path = "theme.rs"]
mod theme;
use theme::{
    ASH, BONE, CARBON, CARD_RADIUS, CONTROL_HEIGHT, CONTROL_RADIUS, FOG, GAP, GRAPHITE, MIST,
    OBSIDIAN, PAPER, PILL_RADIUS, Pixels, SMOKE, TAG_RADIUS, VOID, control,
};

use crate::{
    clipboard::{self, Paste},
    media::{Engine, Metadata, Player},
    playback::{Direction, PLAYBACK_SPEEDS, Playback, Step, timestamp},
    viewport::{Filter, GRID_SIZES, View, load_grid},
};

const WIPE_HANDLE_RADIUS: f32 = 16.0;
const MODE_WIDTHS: [f32; 4] = [99.0, 70.0, 71.0, 55.0];
const MODES_WIDTH: f32 = 313.0;
const HEADER_LEADING: [f32; 2] = [82.0, 72.0];
const HEADER_TRAILING: [f32; 4] = [104.0, 79.0, 78.0, 68.0];

fn chrome_rule(response: &egui::Response, bottom: bool) {
    let painter = response.ctx.layer_painter(response.layer_id);
    Pixels::for_painter(&painter).rule(&painter, response.rect, bottom, GRAPHITE);
}

fn header_regions(origin: Pos2, width: f32) -> [Rect; 3] {
    let leading = HEADER_LEADING.iter().sum::<f32>() + GAP;
    let trailing = HEADER_TRAILING.iter().sum::<f32>() + 3.0 * GAP;
    let height = CONTROL_HEIGHT + 6.0;
    let center = (width - MODES_WIDTH) * 0.5;
    let right = (width - trailing).max(0.0);
    let row = height + GAP;
    let (mode_y, tool_y) = if center >= leading + GAP && center + MODES_WIDTH + GAP <= right {
        (0.0, 0.0)
    } else if leading + GAP <= right {
        (row, 0.0)
    } else {
        (row, 2.0 * row)
    };
    [
        Rect::from_min_size(origin, vec2(leading.min(width), height)),
        Rect::from_min_size(
            origin + vec2(center.max(0.0), mode_y),
            vec2(MODES_WIDTH.min(width), height),
        ),
        Rect::from_min_size(
            origin + vec2(right, tool_y),
            vec2(trailing.min(width), height),
        ),
    ]
}

fn header_panel(ctx: &Context) -> TopBottomPanel {
    let margin = Margin::symmetric(12.0, 8.0);
    let width = (ctx.available_rect().width() - margin.sum().x).max(0.0);
    let height = header_regions(Pos2::ZERO, width)
        .into_iter()
        .map(|region| region.bottom())
        .fold(0.0, f32::max);
    TopBottomPanel::top("toolbar")
        .exact_height(height + margin.sum().y)
        .show_separator_line(false)
        .frame(Frame::none().fill(CARBON).inner_margin(margin))
}

fn control_row(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let rect = Pixels::new(ui.ctx().pixels_per_point()).rect(rect);
    ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    )
}

fn zoom_readout(preset: Option<f32>, fit_percent: u32) -> String {
    preset.map_or_else(
        || format!("Fit · {fit_percent}%"),
        |scale| format!("{:.0}%", scale * 100.0),
    )
}

fn pane_font() -> FontId {
    FontId::proportional(13.0)
}

fn filename_galley(
    painter: &egui::Painter,
    name: &str,
    max_width: f32,
    color: Color32,
    font: FontId,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}

fn paint_cross(painter: &egui::Painter, center: Pos2, color: Color32) {
    let px = Pixels::for_painter(painter);
    for direction in [vec2(3.6, 3.6), vec2(3.6, -3.6)] {
        painter.line_segment(
            [px.point(center - direction), px.point(center + direction)],
            px.stroke(color),
        );
    }
}

fn tab_items(tab: Rect) -> (Rect, Rect) {
    let close = Rect::from_center_size(tab.right_center() - vec2(16.0, 0.0), Vec2::splat(24.0));
    (
        Rect::from_min_max(tab.min, pos2(close.left(), tab.bottom())),
        close,
    )
}

enum EmptyAction {
    Open,
    Paste,
    TestGrids,
}

fn empty_card(bounds: Rect) -> Rect {
    let width = (bounds.width() - 28.0).clamp(0.0, 536.0);
    let height = (bounds.height() - 20.0).clamp(0.0, 236.0);
    Rect::from_center_size(bounds.center(), vec2(width, height))
}

fn draw_empty_state(ui: &mut Ui) -> Option<EmptyAction> {
    let bounds = ui.available_rect_before_wrap();
    ui.allocate_rect(bounds, Sense::hover());
    let px = Pixels::new(ui.ctx().pixels_per_point());
    let card = px.rect(empty_card(bounds));
    if !card.is_positive() {
        return None;
    }
    let painter = ui.painter().with_clip_rect(card);
    painter.add(px.outlined(card, CARD_RADIUS, CARBON, GRAPHITE));
    let content = px.rect(card.shrink2(vec2(24.0, 18.0)));
    let mut body = ui.new_child(
        UiBuilder::new()
            .id_salt("dropzone-copy")
            .max_rect(content)
            .layout(Layout::top_down(Align::Center)),
    );
    body.set_clip_rect(card.intersect(ui.clip_rect()));
    body.spacing_mut().item_spacing.y = 5.0;
    if card.height() >= 220.0 {
        let (icon, _) = body.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
        let center = px.point(icon.center());
        let painter = body.painter();
        painter.add(px.outlined(icon, CONTROL_RADIUS, OBSIDIAN, GRAPHITE));
        let stroke = px.stroke(FOG);
        let tray = [
            vec2(-9.0, 3.0),
            vec2(-9.0, 9.0),
            vec2(9.0, 9.0),
            vec2(9.0, 3.0),
        ];
        painter.add(egui::Shape::line(
            tray.map(|offset| px.point(center + offset)).to_vec(),
            stroke,
        ));
        painter.line_segment(
            [
                px.point(center + vec2(0.0, -10.0)),
                px.point(center + vec2(0.0, 4.0)),
            ],
            stroke,
        );
        painter.add(egui::Shape::line(
            vec![
                px.point(center + vec2(-4.0, 0.0)),
                px.point(center + vec2(0.0, 4.0)),
                px.point(center + vec2(4.0, 0.0)),
            ],
            stroke,
        ));
        body.add_space(4.0);
    }
    body.label(
        RichText::new("Drop files to compare")
            .font(theme::display(26.0))
            .color(PAPER),
    );
    body.add_space(3.0);
    body.add(
        egui::Label::new(
            RichText::new("Images   PNG, JPEG, WebP, AVIF, BMP, TIFF")
                .size(12.0)
                .color(FOG),
        )
        .wrap(),
    );
    body.add(
        egui::Label::new(
            RichText::new("Videos   MP4, MKV, WebM, MOV, AVI")
                .size(12.0)
                .color(FOG),
        )
        .wrap(),
    );

    let widths = [96.0, 202.0, 116.0];
    let total = widths.iter().sum::<f32>() + 2.0 * GAP;
    let row_width = total.min(content.width().max(0.0));
    let scale = ((row_width - 2.0 * GAP) / (total - 2.0 * GAP)).clamp(0.0, 1.0);
    let row = Rect::from_center_size(
        pos2(content.center().x, content.bottom() - CONTROL_HEIGHT * 0.5),
        vec2(row_width, CONTROL_HEIGHT),
    );
    let mut actions = control_row(ui, "dropzone-actions", row);
    if actions
        .add(control("Open Files", widths[0] * scale).primary())
        .clicked()
    {
        Some(EmptyAction::Open)
    } else if actions
        .add(control("Paste from Clipboard (Ctrl+V)", widths[1] * scale))
        .clicked()
    {
        Some(EmptyAction::Paste)
    } else if actions
        .add(control("Load Test Grids", widths[2] * scale))
        .clicked()
    {
        Some(EmptyAction::TestGrids)
    } else {
        None
    }
}

fn transport_time(elapsed: f64, duration: f64) -> String {
    let total = if duration > 0.0 {
        timestamp(duration)
    } else {
        "—".into()
    };
    format!("{} / {total}", timestamp(elapsed))
}

fn scrub_time(track: Rect, x: f32, duration: f64) -> f64 {
    f64::from(((x - track.left()) / track.width()).clamp(0.0, 1.0)) * duration
}

fn draw_scrub_track(
    painter: &egui::Painter,
    track: Rect,
    position: f64,
    duration: f64,
    hovered: bool,
) {
    let px = Pixels::for_painter(painter);
    let rail = Rect::from_min_size(
        pos2(track.left(), px.snap(track.center().y)),
        vec2(track.width(), px.one()),
    );
    let rail = px.rect(rail);
    px.solid(painter, rail, if hovered { SMOKE } else { GRAPHITE });
    if duration <= 0.0 {
        return;
    }
    let x = px.snap(rail.left() + rail.width() * (position / duration).clamp(0.0, 1.0) as f32);
    if x > rail.left() {
        px.solid(
            painter,
            Rect::from_min_max(rail.min, pos2(x, rail.bottom())),
            BONE,
        );
    }
    let thumb_size = if hovered { 13.0 } else { 10.0 };
    painter.add(px.outlined(
        Rect::from_center_size(pos2(x, rail.center().y), Vec2::splat(thumb_size)),
        PILL_RADIUS,
        if hovered { PAPER } else { BONE },
        CARBON,
    ));
}

fn scrub_tooltip(ctx: &Context, track: Rect, cursor: Pos2, duration: f64) {
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("scrub-timestamp")));
    let px = Pixels::for_painter(&painter);
    let time = timestamp(scrub_time(track, cursor.x, duration));
    let galley = painter.layout_no_wrap(time, FontId::monospace(12.0), BONE);
    let size = galley.size() + vec2(18.0, 10.0);
    let screen = ctx.screen_rect();
    let x = (cursor.x.clamp(track.left(), track.right()) - size.x * 0.5)
        .clamp(screen.left(), (screen.right() - size.x).max(screen.left()));
    let bubble = Rect::from_min_size(pos2(x, track.top() - size.y - 8.0), size);
    painter.add(px.outlined(bubble, PILL_RADIUS, OBSIDIAN, SMOKE));
    painter.galley(
        px.point(bubble.center() - galley.size() * 0.5),
        galley,
        BONE,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutMode {
    SideBySide,
    Stacked,
    Tabbed,
    Wipe,
}

impl LayoutMode {
    fn pane_rect(self, bounds: Rect, index: usize, count: usize, density: f32) -> Rect {
        let split = |start: f32, end: f32| {
            let start = (start * density).round();
            let pixels = (end * density).round() - start;
            let gap = if pixels >= (2 * count) as f32 {
                1.0
            } else {
                0.0
            };
            let width = (pixels - gap * (count - 1) as f32) / count as f32;
            let position =
                |edge| (start + (width * edge as f32).round() + gap * index as f32) / density;
            (position(index), position(index + 1))
        };
        match self {
            Self::SideBySide => {
                let (left, right) = split(bounds.left(), bounds.right());
                Rect::from_min_max(pos2(left, bounds.top()), pos2(right, bounds.bottom()))
            }
            Self::Stacked => {
                let (top, bottom) = split(bounds.top(), bounds.bottom());
                Rect::from_min_max(pos2(bounds.left(), top), pos2(bounds.right(), bottom))
            }
            Self::Tabbed | Self::Wipe => bounds,
        }
    }
}

struct Wipe {
    left: usize,
    fraction: f32,
    return_layout: LayoutMode,
    grab_offset: Option<f32>,
}

impl Default for Wipe {
    fn default() -> Self {
        Self {
            left: 0,
            fraction: 0.5,
            return_layout: LayoutMode::SideBySide,
            grab_offset: None,
        }
    }
}

impl Wipe {
    fn divider(&self, bounds: Rect, density: f32) -> f32 {
        let x = bounds.left() + bounds.width() * self.fraction;
        ((x * density).round() / density).clamp(bounds.left(), bounds.right())
    }

    fn clip(&self, bounds: Rect, index: usize, density: f32) -> Rect {
        let x = self.divider(bounds, density);
        if index == self.left {
            Rect::from_min_max(bounds.min, pos2(x, bounds.bottom()))
        } else {
            Rect::from_min_max(pos2(x, bounds.top()), bounds.max)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Overlay {
    Properties,
    Shortcuts,
}

enum CloseAction {
    Pane(u64),
    Others(u64),
}

enum PaneMenu {
    Reveal,
    CloseOthers,
}

enum Source {
    File(Box<FileMedia>),
    Sample(&'static str),
}

enum MediaPath {
    Local(PathBuf),
    Clipboard(tempfile::TempPath),
}

struct FileMedia {
    // Drop the decoder before deleting a pasted image's temporary file.
    player: Option<Player>,
    path: MediaPath,
    metadata: Option<Metadata>,
    error: Option<String>,
    visible: bool,
    aligned: Option<(u64, Instant)>,
}

impl FileMedia {
    fn new(path: MediaPath) -> Self {
        Self {
            player: None,
            path,
            metadata: None,
            error: None,
            visible: false,
            aligned: None,
        }
    }

    fn path(&self) -> &Path {
        match &self.path {
            MediaPath::Local(path) => path,
            MediaPath::Clipboard(path) => path.as_ref(),
        }
    }

    fn video(&self) -> Option<&Metadata> {
        self.metadata
            .as_ref()
            .filter(|metadata| metadata.video && self.error.is_none())
    }

    fn visible_video(&self) -> Option<(&Metadata, &Player)> {
        self.visible.then_some(())?;
        Some((self.video()?, self.player.as_ref()?))
    }
}

struct Pane {
    id: u64,
    source: Source,
    grid: usize,
}

struct Region {
    index: usize,
    rect: Rect,
    clip: Rect,
    source_size: Option<Vec2>,
}

impl Region {
    fn close_button(&self) -> Option<Rect> {
        let size = 24.0_f32
            .min(self.clip.width() - 8.0)
            .min(self.clip.height() - 8.0);
        (size >= 12.0).then(|| {
            Rect::from_min_size(
                self.clip.right_top() + vec2(-size - 4.0, 4.0),
                Vec2::splat(size),
            )
        })
    }
}

struct PanDrag {
    pane_id: u64,
    button: PointerButton,
    point: Pos2,
}

impl Pane {
    fn file(&self) -> Option<&FileMedia> {
        match &self.source {
            Source::File(file) => Some(file),
            Source::Sample(_) => None,
        }
    }

    fn file_mut(&mut self) -> Option<&mut FileMedia> {
        match &mut self.source {
            Source::File(file) => Some(file),
            Source::Sample(_) => None,
        }
    }

    fn name(&self) -> Cow<'_, str> {
        match &self.source {
            Source::Sample(name) => Cow::Borrowed(name),
            Source::File(file) => match &file.path {
                MediaPath::Local(path) => path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy(),
                MediaPath::Clipboard(_) => {
                    Cow::Owned(format!("Clipboard image {}.png", self.id + 1))
                }
            },
        }
    }

    fn location(&self) -> Cow<'_, str> {
        match &self.source {
            Source::Sample(_) => Cow::Borrowed("Built-in grid"),
            Source::File(file) => match &file.path {
                MediaPath::Local(path) => path.parent().unwrap_or(path).to_string_lossy(),
                MediaPath::Clipboard(_) => Cow::Borrowed("Clipboard"),
            },
        }
    }

    fn local_path(&self) -> Option<&Path> {
        match &self.file()?.path {
            MediaPath::Local(path) => Some(path),
            MediaPath::Clipboard(_) => None,
        }
    }

    fn size(&self) -> Option<Vec2> {
        match &self.source {
            Source::Sample(_) => {
                let [w, h] = GRID_SIZES[self.grid];
                Some(vec2(w as f32, h as f32))
            }
            Source::File(file) => file
                .player
                .as_ref()?
                .extent()
                .map(|[w, h]| vec2(w as f32, h as f32)),
        }
    }
}

pub struct FrameDiff {
    panes: Vec<Pane>,
    next_id: u64,
    active: usize,
    titled_pane: Option<u64>,
    previous_tab: Option<u64>,
    tab_held: bool,
    layout: LayoutMode,
    wipe: Wipe,
    view: View,
    drag: Option<PanDrag>,
    filter: Filter,
    fit_percent: u32,
    key_zoom: f32,
    overlay: Option<Overlay>,
    grids: [[Option<TextureHandle>; 2]; GRID_SIZES.len()],
    gl: Option<Arc<glow::Context>>,
    media: Option<Result<Rc<Engine>, String>>,
    pane_menu_open: bool,
    pending_close: Option<CloseAction>,
    skipped: usize,
    notice: Option<String>,
    playback: Playback,
    timeline_drag: bool,
}

impl FrameDiff {
    pub fn new(ctx: &Context, paths: Vec<PathBuf>, gl: Option<Arc<glow::Context>>) -> Self {
        theme::install(ctx);

        let mut app = Self {
            panes: Vec::new(),
            next_id: 0,
            active: 0,
            titled_pane: None,
            previous_tab: None,
            tab_held: false,
            layout: LayoutMode::SideBySide,
            wipe: Wipe::default(),
            view: View::default(),
            drag: None,
            filter: Filter::Auto,
            fit_percent: 100,
            key_zoom: 1.0,
            overlay: None,
            grids: Default::default(),
            gl,
            media: None,
            pane_menu_open: false,
            pending_close: None,
            skipped: 0,
            notice: None,
            playback: Playback::default(),
            timeline_drag: false,
        };
        app.add_files(paths.into_iter().map(Some));
        app
    }

    fn add_pane(&mut self, source: Source) {
        self.panes.push(Pane {
            id: self.next_id,
            source,
            grid: self.panes.len() % GRID_SIZES.len(),
        });
        self.next_id += 1;
    }

    fn add_files(&mut self, paths: impl IntoIterator<Item = Option<PathBuf>>) {
        self.skipped = 0;
        for path in paths {
            match path.and_then(|path| std::path::absolute(path).ok()) {
                Some(path) if path.is_file() => self.add_pane(Source::File(Box::new(
                    FileMedia::new(MediaPath::Local(path)),
                ))),
                _ => self.skipped += 1,
            }
        }
    }

    fn paste(&mut self) {
        self.notice = None;
        match clipboard::read() {
            Ok(Some(Paste::Files(paths))) => self.add_files(paths.into_iter().map(Some)),
            Ok(Some(Paste::Image(path))) => self.add_pane(Source::File(Box::new(FileMedia::new(
                MediaPath::Clipboard(path),
            )))),
            Ok(None) => {
                self.notice = Some("Copy an image or media files, then paste them here.".into())
            }
            Err(error) => self.notice = Some(format!("Clipboard: {error}")),
        }
    }

    fn pick_files(&mut self, frame: &eframe::Frame) {
        let dialog = rfd::FileDialog::new()
            .set_parent(frame)
            .set_title("Add files to FrameDiff")
            .add_filter(
                "Media files",
                &[
                    "png", "jpg", "jpeg", "webp", "avif", "bmp", "tif", "tiff", "mp4", "mkv",
                    "webm", "mov", "avi",
                ],
            )
            .add_filter("All files", &["*"]);
        if let Some(paths) = dialog.pick_files() {
            self.add_files(paths.into_iter().map(Some));
        }
    }

    fn clear(&mut self) {
        if self.layout == LayoutMode::Wipe {
            self.select_layout(self.wipe.return_layout);
        }
        self.panes.clear();
        self.active = 0;
        self.wipe = Wipe::default();
        self.skipped = 0;
        self.notice = None;
        self.overlay = None;
        self.timeline_drag = false;
        self.playback = Playback::default();
        self.view = View::default();
        self.fit_percent = 100;
        self.drag = None;
        self.pane_menu_open = false;
        self.pending_close = None;
        if self.media.as_ref().is_some_and(Result::is_err) {
            self.media = None;
        }
    }

    fn close_pane(&mut self, index: usize) {
        self.panes.remove(index);
        if self.panes.is_empty() {
            self.clear();
        } else if index < self.active || self.active == self.panes.len() {
            self.active -= 1;
        }
        if index < self.wipe.left {
            self.wipe.left -= 1;
        } else if self.wipe.left >= self.panes.len() {
            self.wipe.left = 0;
        }
        if self.layout == LayoutMode::Wipe && self.panes.len() < 2 {
            self.select_layout(self.wipe.return_layout);
        }
    }

    fn apply_close(&mut self, action: CloseAction) {
        match action {
            CloseAction::Pane(id) => {
                if let Some(index) = self.panes.iter().position(|pane| pane.id == id) {
                    self.close_pane(index);
                }
            }
            CloseAction::Others(id) => {
                if self.panes.iter().any(|pane| pane.id == id) {
                    self.panes.retain(|pane| pane.id == id);
                    self.active = 0;
                    self.wipe.left = 0;
                    self.drag = None;
                    if self.layout == LayoutMode::Wipe {
                        self.select_layout(self.wipe.return_layout);
                    }
                }
            }
        }
    }

    fn select_layout(&mut self, layout: LayoutMode) {
        if layout == LayoutMode::Wipe {
            if self.panes.len() < 2 || self.layout == LayoutMode::Wipe {
                return;
            }
            self.wipe.left = self.active;
            self.wipe.return_layout = self.layout;
        }
        if self.layout != layout {
            self.drag = None;
            self.wipe.grab_offset = None;
            self.layout = layout;
        }
    }

    fn toggle_wipe(&mut self) {
        self.select_layout(if self.layout == LayoutMode::Wipe {
            self.wipe.return_layout
        } else {
            LayoutMode::Wipe
        });
    }

    fn select_tab(&mut self, index: usize) {
        self.active = index;
        if self.layout == LayoutMode::Wipe {
            self.wipe.left = index;
        }
    }

    fn toggle_overlay(&mut self, overlay: Overlay) {
        self.overlay = (self.overlay != Some(overlay)).then_some(overlay);
    }

    fn update_title(&mut self, ctx: &Context) {
        let pane = self.panes.get(self.active);
        let id = pane.map(|pane| pane.id);
        if self.titled_pane != id {
            self.titled_pane = id;
            let title = pane.map_or_else(
                || "FrameDiff".into(),
                |pane| format!("{} — FrameDiff", pane.name()),
            );
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn shortcuts(&mut self, ctx: &Context) -> bool {
        let now = Instant::now();
        let has_video = self.longest_video().is_some();
        let mut paste = false;
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if self.overlay.is_none()
                    && !*repeat
                    && !modifiers.alt
                    && (matches!(key, Key::Paste) || (*key == Key::V && modifiers.ctrl))
                {
                    paste = true;
                    return false;
                }
                if modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd {
                    return true;
                }
                if *repeat
                    && !matches!(
                        key,
                        Key::Plus | Key::Equals | Key::Minus | Key::OpenBracket | Key::CloseBracket
                    )
                {
                    return true;
                }
                match key {
                    Key::I if !self.panes.is_empty() => self.toggle_overlay(Overlay::Properties),
                    Key::Questionmark | Key::F1 => self.toggle_overlay(Overlay::Shortcuts),
                    Key::Slash if modifiers.shift => self.toggle_overlay(Overlay::Shortcuts),
                    Key::Escape if self.overlay.is_some() => self.overlay = None,
                    _ => {
                        if self.overlay.is_some() {
                            return true;
                        }
                        return self.viewer_shortcut(*key, has_video, now);
                    }
                }
                false
            });
        });
        paste
    }

    fn viewer_shortcut(&mut self, key: Key, has_video: bool, now: Instant) -> bool {
        match key {
            Key::Num1 => self.select_layout(LayoutMode::SideBySide),
            Key::Num2 => self.select_layout(LayoutMode::Stacked),
            Key::Num3 => self.select_layout(LayoutMode::Tabbed),
            Key::W => self.toggle_wipe(),
            Key::P => self.filter = self.filter.next(),
            Key::F | Key::R | Key::Num0 => self.view.set_preset(None),
            Key::Plus | Key::Equals => self.key_zoom *= 1.5,
            Key::Minus => self.key_zoom /= 1.5,
            Key::Space if has_video => self.playback.toggle(now),
            Key::Period if has_video => self.playback.queue_step(Direction::Next, now),
            Key::Comma if has_video => self.playback.queue_step(Direction::Previous, now),
            Key::M if has_video => self.playback.muted = !self.playback.muted,
            Key::OpenBracket if has_video => {
                self.playback.set_speed(self.playback.speed() - 0.25, now)
            }
            Key::CloseBracket if has_video => {
                self.playback.set_speed(self.playback.speed() + 0.25, now)
            }
            _ => return true,
        }
        false
    }

    fn toolbar(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let panel = header_panel(ctx).show(ctx, |ui| self.header_controls(ui));
        chrome_rule(&panel.response, true);
        if panel.inner {
            self.pick_files(frame);
        }
    }

    fn header_controls(&mut self, ui: &mut Ui) -> bool {
        let regions = header_regions(ui.next_widget_position(), ui.available_width());
        ui.allocate_rect(
            regions[0].union(regions[1]).union(regions[2]),
            Sense::hover(),
        );

        let mut leading = control_row(ui, "header-leading", regions[0]);
        let open = leading
            .add(control("+ Open", HEADER_LEADING[0]).primary())
            .on_hover_text("Open media files")
            .clicked();
        if leading
            .add(control(self.filter.label(), HEADER_LEADING[1]))
            .on_hover_text("Cycle Auto, Nearest and Linear filtering (P)")
            .clicked()
        {
            self.filter = self.filter.next();
        }

        let px = Pixels::new(ui.ctx().pixels_per_point());
        ui.painter()
            .add(px.outlined(regions[1], CONTROL_RADIUS, VOID, GRAPHITE));
        let mut modes = control_row(ui, "header-modes", regions[1].shrink(3.0));
        modes.spacing_mut().item_spacing.x = 4.0;
        for ((mode, label, shortcut), width) in [
            (LayoutMode::SideBySide, "Side-by-Side", "Side-by-Side (1)"),
            (LayoutMode::Stacked, "Stacked", "Stacked (2)"),
            (LayoutMode::Tabbed, "Tabbed", "Tabbed (3 / Tab)"),
            (LayoutMode::Wipe, "Wipe", "Wipe comparison (W)"),
        ]
        .into_iter()
        .zip(MODE_WIDTHS)
        {
            let enabled = mode != LayoutMode::Wipe || self.panes.len() >= 2;
            let active = self.layout == mode;
            let response = modes.add_enabled(enabled, control(label, width).selected(active));
            if active {
                px.rule(
                    modes.painter(),
                    response.rect.shrink2(vec2(8.0, 3.0)),
                    true,
                    BONE,
                );
            }
            if response.on_hover_text(shortcut).clicked() {
                if mode == LayoutMode::Wipe {
                    self.toggle_wipe();
                } else {
                    self.select_layout(mode);
                }
            }
        }

        let mut tools = control_row(ui, "header-tools", regions[2]);
        let preset = self.view.preset();
        theme::selector(
            &mut tools,
            "zoom-preset",
            HEADER_TRAILING[0],
            &zoom_readout(preset, self.fit_percent),
            |ui| {
                for (scale, label) in [
                    (None, "Fit"),
                    (Some(0.25), "25%"),
                    (Some(0.5), "50%"),
                    (Some(1.0), "100%"),
                    (Some(2.0), "200%"),
                    (Some(4.0), "400%"),
                    (Some(8.0), "800%"),
                ] {
                    if ui.selectable_label(scale == preset, label).clicked() {
                        self.view.set_preset(scale);
                    }
                }
            },
        )
        .on_hover_text("Zoom presets (+ / −) and fit (F / R / 0)");
        if tools
            .add_enabled(
                !self.panes.is_empty(),
                control("Properties", HEADER_TRAILING[1])
                    .selected(self.overlay == Some(Overlay::Properties)),
            )
            .on_hover_text("File and media properties (I)")
            .clicked()
        {
            self.toggle_overlay(Overlay::Properties);
        }
        if tools
            .add(
                control("Shortcuts", HEADER_TRAILING[2])
                    .selected(self.overlay == Some(Overlay::Shortcuts)),
            )
            .on_hover_text("Keyboard shortcuts (? / F1)")
            .clicked()
        {
            self.toggle_overlay(Overlay::Shortcuts);
        }
        if tools
            .add_enabled(
                !self.panes.is_empty(),
                control("Clear All", HEADER_TRAILING[3]),
            )
            .clicked()
        {
            self.clear();
        }
        open
    }

    fn tabs(&mut self, ctx: &Context) {
        let base = if self.layout == LayoutMode::Wipe {
            self.wipe.left
        } else {
            self.active
        };
        let active_id = self.panes[base].id;
        let mut selected = None;
        let mut closed = None;
        let panel = TopBottomPanel::top("tabs")
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(CARBON)
                    .inner_margin(Margin::symmetric(12.0, 5.0)),
            )
            .show(ctx, |ui| {
                ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, pane) in self.panes.iter().enumerate() {
                                ui.push_id(pane.id, |ui| {
                                    let name = pane.name();
                                    let active = base == index;
                                    let font = if active {
                                        theme::medium(13.0)
                                    } else {
                                        pane_font()
                                    };
                                    let px = Pixels::new(ui.ctx().pixels_per_point());
                                    let width = ui
                                        .painter()
                                        .layout_no_wrap(name.to_string(), font.clone(), MIST)
                                        .size()
                                        .x;
                                    let (tab, _) = ui.allocate_exact_size(
                                        vec2((width + 46.0).clamp(112.0, 224.0), CONTROL_HEIGHT),
                                        Sense::hover(),
                                    );
                                    let tab = px.rect(tab);
                                    let (label_rect, close_rect) = tab_items(tab);
                                    let close_rect = px.rect(close_rect);
                                    let label = ui.interact(
                                        label_rect,
                                        ui.id().with("select"),
                                        Sense::click(),
                                    );
                                    let close = ui.interact(
                                        close_rect,
                                        ui.id().with("close"),
                                        Sense::click(),
                                    );
                                    if active || label.hovered() || close.hovered() {
                                        ui.painter().add(px.outlined(
                                            tab,
                                            CONTROL_RADIUS,
                                            OBSIDIAN,
                                            SMOKE,
                                        ));
                                    }
                                    if active {
                                        px.rule(
                                            ui.painter(),
                                            tab.shrink2(vec2(10.0, 3.0)),
                                            true,
                                            BONE,
                                        );
                                    }
                                    let color = if active { PAPER } else { MIST };
                                    let filename = filename_galley(
                                        ui.painter(),
                                        name.as_ref(),
                                        label_rect.width() - 12.0,
                                        color,
                                        font,
                                    );
                                    let text_pos = pos2(
                                        label_rect.left() + 10.0,
                                        label_rect.center().y - filename.size().y * 0.5,
                                    );
                                    ui.painter().galley(px.point(text_pos), filename, color);
                                    if close.hovered() {
                                        px.fill(ui.painter(), close_rect, CONTROL_RADIUS, SMOKE);
                                    }
                                    paint_cross(
                                        ui.painter(),
                                        close_rect.center(),
                                        if close.hovered() { PAPER } else { ASH },
                                    );
                                    if active && self.previous_tab != Some(active_id) {
                                        label.scroll_to_me(None);
                                    }
                                    if label.on_hover_text(name.as_ref()).clicked() {
                                        selected = Some(index);
                                    }
                                    if close.on_hover_text("Close tab").clicked() {
                                        closed = Some(pane.id);
                                    }
                                });
                            }
                        });
                    });
            });
        chrome_rule(&panel.response, true);
        self.previous_tab = Some(active_id);
        if let Some(index) = selected {
            self.select_tab(index);
        }
        if let Some(id) = closed {
            self.pending_close = Some(CloseAction::Pane(id));
            ctx.request_repaint();
        }
    }

    fn empty_state(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        match draw_empty_state(ui) {
            Some(EmptyAction::Open) => self.pick_files(frame),
            Some(EmptyAction::Paste) => self.paste(),
            Some(EmptyAction::TestGrids) => {
                self.skipped = 0;
                for name in ["sample-wide.png", "sample-square.png", "sample-tall.png"] {
                    self.add_pane(Source::Sample(name));
                }
            }
            None => return,
        }
        ui.ctx().request_repaint();
    }

    fn wipe_input(&mut self, ui: &Ui, bounds: Rect, density: f32) -> bool {
        if self.layout != LayoutMode::Wipe {
            return false;
        }
        let x = self.wipe.divider(bounds, density);
        // Leave the pane close buttons above the divider's drag target.
        let grab_target = Rect::from_min_max(
            pos2(x - 8.0, bounds.top() + 32.0),
            pos2(x + 8.0, bounds.bottom()),
        )
        .intersect(bounds);
        let handle_center = pos2(x, bounds.center().y);
        let over_divider = |point: Pos2| {
            bounds.contains(point)
                && (grab_target.contains(point)
                    || (point.y >= bounds.top() + 32.0
                        && handle_center.distance(point) <= WIPE_HANDLE_RADIUS + 3.0))
        };
        let (used, hovered) = ui.input(|input| {
            let mut used = self.wipe.grab_offset.is_some();
            if !input.focused {
                self.wipe.grab_offset = None;
                return (used, false);
            }
            for event in &input.events {
                match *event {
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    } if self.drag.is_none() && over_divider(pos) => {
                        self.wipe.grab_offset = Some(x - pos.x);
                        used = true;
                    }
                    Event::PointerMoved(pos) if let Some(offset) = self.wipe.grab_offset => {
                        self.wipe.fraction =
                            ((pos.x + offset - bounds.left()) / bounds.width()).clamp(0.0, 1.0);
                    }
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    } if let Some(offset) = self.wipe.grab_offset.take() => {
                        self.wipe.fraction =
                            ((pos.x + offset - bounds.left()) / bounds.width()).clamp(0.0, 1.0);
                    }
                    Event::PointerGone => self.wipe.grab_offset = None,
                    _ => {}
                }
            }
            (used, input.pointer.hover_pos().is_some_and(over_divider))
        });
        if used || (hovered && self.drag.is_none()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        used
    }

    fn viewport_input(&mut self, ui: &Ui, regions: &[Region]) {
        let hovered = |point| regions.iter().find(|region| region.clip.contains(point));
        let density = ui.ctx().pixels_per_point();
        let key_zoom = std::mem::replace(&mut self.key_zoom, 1.0);
        let zoom_changed = ui.input(|input| {
            if !input.focused {
                self.drag = None;
                return false;
            }

            // Follow the pointer events in order so a short drag can finish within one update.
            for event in &input.events {
                match *event {
                    Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        ..
                    } if self.drag.is_none()
                        && matches!(button, PointerButton::Primary | PointerButton::Middle) =>
                    {
                        if let Some(region) = hovered(pos)
                            && !region
                                .close_button()
                                .is_some_and(|close| close.contains(pos))
                        {
                            self.active = region.index;
                            self.drag = Some(PanDrag {
                                pane_id: self.panes[region.index].id,
                                button,
                                point: pos,
                            });
                        }
                    }
                    Event::PointerMoved(pos) => self.drag_to(regions, density, pos),
                    Event::PointerButton {
                        pos,
                        button,
                        pressed: false,
                        ..
                    } if self.drag.as_ref().is_some_and(|drag| drag.button == button) => {
                        self.drag_to(regions, density, pos);
                        self.drag = None;
                    }
                    Event::PointerGone => self.drag = None,
                    _ => {}
                }
            }

            let wheel: f32 = input
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::MouseWheel { unit, delta, .. } => Some(match unit {
                        egui::MouseWheelUnit::Point => delta.y / 40.0,
                        egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => delta.y,
                    }),
                    _ => None,
                })
                .sum();
            if wheel != 0.0
                && let Some(cursor) = input.pointer.hover_pos()
                && let Some(region) = hovered(cursor)
                && let Some(size) = region.source_size
            {
                self.active = region.index;
                self.view
                    .zoom_at(region.rect, size, density, cursor, 1.3_f32.powf(wheel));
                return true;
            }
            if key_zoom != 1.0
                && let Some(region) = regions
                    .iter()
                    .find(|region| region.index == self.active && region.source_size.is_some())
                    .or_else(|| regions.iter().find(|region| region.source_size.is_some()))
                && let Some(size) = region.source_size
            {
                let cursor = input
                    .pointer
                    .hover_pos()
                    .filter(|&p| region.clip.contains(p))
                    .unwrap_or(region.rect.center());
                self.view
                    .zoom_at(region.rect, size, density, cursor, key_zoom);
                return true;
            }
            false
        });
        if self.drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if zoom_changed {
            // The toolbar above the viewport displays the new zoom level on the next pass.
            ui.ctx().request_repaint();
        }
    }

    fn drag_to(&mut self, regions: &[Region], density: f32, point: Pos2) {
        if let Some(drag) = &mut self.drag {
            if let Some(region) = regions
                .iter()
                .find(|region| self.panes[region.index].id == drag.pane_id)
            {
                if let Some(size) = region.source_size {
                    self.view
                        .pan(region.rect, size, density, point - drag.point);
                }
                drag.point = point;
            } else {
                self.drag = None;
            }
        }
    }

    fn visible_panes(&self) -> impl Iterator<Item = usize> + use<> {
        let count = self.panes.len();
        let (layout, active, left) = (self.layout, self.active, self.wipe.left);
        (0..count).filter(move |&index| match layout {
            LayoutMode::Tabbed => index == active,
            LayoutMode::Wipe => index == left || index == (left + 1) % count,
            _ => true,
        })
    }

    fn update_media(&mut self, ctx: &Context) {
        let mut visible = self.visible_panes().peekable();
        for (index, pane) in self.panes.iter_mut().enumerate() {
            let show = visible.next_if_eq(&index).is_some();
            let Some(file) = pane.file_mut() else {
                continue;
            };
            if file.visible != show {
                file.player = None;
                file.aligned = None;
                file.visible = show;
            }
        }
        for pane in &mut self.panes {
            let Some(file) = pane.file_mut() else {
                continue;
            };
            if file.error.is_some() {
                continue;
            }
            if file.player.is_none() {
                if !file.visible && file.metadata.is_some() {
                    continue;
                }
                let engine = self.media.get_or_insert_with(|| {
                    Engine::load(
                        self.gl
                            .clone()
                            .ok_or("The OpenGL renderer is unavailable.")?,
                    )
                });
                match engine
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|engine| engine.open(file.path(), file.visible, ctx))
                {
                    Ok(player) => file.player = Some(player),
                    Err(error) => {
                        file.error = Some(error);
                        continue;
                    }
                }
            }
            let player = file.player.as_mut().expect("player just opened");
            if let Err(error) = player.update() {
                file.error = Some(error);
                file.player = None;
                continue;
            }
            if let Some(metadata) = player.metadata()
                && file.metadata.as_ref() != Some(metadata)
            {
                file.metadata = Some(metadata.clone());
            }
            if !file.visible && player.ready() {
                file.player = None;
            }
        }
    }

    fn longest_video(&self) -> Option<&Metadata> {
        self.panes
            .iter()
            .filter_map(|pane| pane.file()?.video())
            .max_by(|left, right| {
                left.duration
                    .unwrap_or(0.0)
                    .total_cmp(&right.duration.unwrap_or(0.0))
            })
    }

    fn playback_bar(&mut self, ctx: &Context, duration: f64, now: Instant) {
        let panel = TopBottomPanel::bottom("playback")
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(CARBON)
                    .inner_margin(Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let play = if self.playback.playing {
                        "Pause"
                    } else {
                        "Play"
                    };
                    if ui
                        .add(control(play, 72.0).selected(self.playback.playing))
                        .on_hover_text("Play or pause (Space)")
                        .clicked()
                    {
                        self.playback.toggle(now);
                    }
                    for (label, hint, direction) in [
                        ("‹", "Previous frame (,)", Direction::Previous),
                        ("›", "Next frame (.)", Direction::Next),
                    ] {
                        if ui
                            .add(control(RichText::new(label).size(17.0), 31.0))
                            .on_hover_text(hint)
                            .clicked()
                        {
                            self.playback.queue_step(direction, now);
                        }
                    }

                    let position = self.playback.position(now);
                    let time = transport_time(position, duration);
                    let reserved_time = if duration > 0.0 {
                        transport_time(duration, duration)
                    } else {
                        time.clone()
                    };
                    let font = FontId::monospace(12.0);
                    let time_width = ui
                        .painter()
                        .layout_no_wrap(reserved_time, font.clone(), MIST)
                        .size()
                        .x
                        + 10.0;
                    let (time_rect, _) =
                        ui.allocate_exact_size(vec2(time_width, CONTROL_HEIGHT), Sense::hover());
                    let time_color = if duration > 0.0 { BONE } else { FOG };
                    let px = Pixels::for_painter(ui.painter());
                    ui.painter().text(
                        px.point(time_rect.center()),
                        Align2::CENTER_CENTER,
                        time,
                        font,
                        time_color,
                    );

                    const SPEED_WIDTH: f32 = 68.0;
                    const MUTE_WIDTH: f32 = 74.0;
                    let track_width =
                        (ui.available_width() - SPEED_WIDTH - MUTE_WIDTH - 2.0 * GAP).max(1.0);
                    let (hitbox, response) =
                        ui.allocate_exact_size(vec2(track_width, CONTROL_HEIGHT), Sense::hover());
                    let track = hitbox.shrink2(vec2(5.0_f32.min(hitbox.width() / 4.0), 0.0));
                    if duration > 0.0 {
                        self.timeline_input(ui, track, duration, now);
                    }
                    let hovered = response.hovered() || self.timeline_drag;
                    draw_scrub_track(
                        ui.painter(),
                        track,
                        self.playback.position(now),
                        duration,
                        hovered,
                    );
                    if duration > 0.0
                        && hovered
                        && self.overlay.is_none()
                        && !self.pane_menu_open
                        && !ui.memory(|memory| memory.any_popup_open())
                        && let Some(point) = ui.input(|input| input.pointer.hover_pos())
                    {
                        scrub_tooltip(ctx, track, point, duration);
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }

                    theme::selector(
                        ui,
                        "playback-speed",
                        SPEED_WIDTH,
                        &format!("{}×", self.playback.speed()),
                        |ui| {
                            for speed in PLAYBACK_SPEEDS {
                                if ui
                                    .selectable_label(
                                        speed == self.playback.speed(),
                                        format!("{speed}×"),
                                    )
                                    .clicked()
                                {
                                    self.playback.set_speed(speed, now);
                                }
                            }
                        },
                    )
                    .on_hover_text("Playback speed ([ / ])");
                    let audio = if self.playback.muted {
                        "Unmute"
                    } else {
                        "Mute"
                    };
                    if ui
                        .add(control(audio, MUTE_WIDTH))
                        .on_hover_text("Toggle audio (M)")
                        .clicked()
                    {
                        self.playback.muted = !self.playback.muted;
                    }
                });
            });
        chrome_rule(&panel.response, false);
    }

    fn timeline_input(&mut self, ui: &Ui, track: Rect, duration: f64, now: Instant) {
        let time = |point: Pos2| scrub_time(track, point.x, duration);
        let blocked = self.overlay.is_some()
            || self.pane_menu_open
            || ui.memory(|memory| memory.any_popup_open());
        ui.input(|input| {
            if blocked || !input.focused {
                if self.timeline_drag {
                    self.timeline_drag = false;
                    self.playback.scrub(self.playback.position(now), false);
                }
                return;
            }
            for event in &input.events {
                match *event {
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    } if track.contains(pos) => {
                        self.timeline_drag = true;
                        self.playback.scrub(time(pos), true);
                    }
                    Event::PointerMoved(pos) if self.timeline_drag => {
                        self.playback.scrub(time(pos), true)
                    }
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    } if self.timeline_drag => {
                        self.timeline_drag = false;
                        self.playback.scrub(time(pos), false);
                    }
                    Event::PointerGone if self.timeline_drag => {
                        self.timeline_drag = false;
                        self.playback.scrub(self.playback.position(now), false);
                    }
                    _ => {}
                }
            }
        });
    }

    fn synchronize(&mut self, ctx: &Context, duration: f64, fps: f64, now: Instant) {
        let clock = self.playback.position(now);
        let longest_ended = self.panes.iter().any(|pane| {
            pane.file()
                .and_then(FileMedia::visible_video)
                .is_some_and(|(metadata, player)| {
                    metadata.duration == Some(duration) && player.at_end()
                })
        });
        let all_ended_without_duration = duration == 0.0 && {
            let mut visible = self
                .panes
                .iter()
                .filter_map(|pane| pane.file()?.visible_video());
            visible.next().is_some_and(|(_, player)| player.at_end())
                && visible.all(|(_, player)| player.at_end())
        };
        let at_end = if duration > 0.0 {
            clock >= duration || (longest_ended && clock + 0.12 >= duration)
        } else {
            all_ended_without_duration
        };
        if self.playback.wants_clock() && self.playback.is_running() && at_end {
            self.playback.scrub(0.0, false);
        }
        if let Some(delay) = self.playback.flush_seek(now) {
            ctx.request_repaint_after(delay);
        }
        let position = self.playback.position(now);
        let revision = self.playback.revision;
        let mut settled = !self.playback.seek_pending();
        let mut paused = true;
        let mut busy = false;
        let mut problem = None;
        let mut reference = None;
        let mut step_position = None;

        for pane in &mut self.panes {
            let id = pane.id;
            let Some(file) = pane
                .file_mut()
                .filter(|file| file.visible && file.video().is_some())
            else {
                continue;
            };
            let Some(player) = &mut file.player else {
                continue;
            };
            let metadata = file.metadata.as_ref().expect("known video");
            let clip_duration = metadata.duration.unwrap_or(f64::INFINITY);
            if player.ready()
                && reference.is_none_or(|(_, longest): (_, f64)| longest < clip_duration)
            {
                reference = Some((id, clip_duration));
            }
            if let Some(step) = &self.playback.step
                && step.reference == id
                && player.ready()
            {
                step_position = Some(player.position());
            }
            let needs_seek = file.aligned.is_none_or(|(applied, _)| applied != revision);
            let drifted = self.playback.is_running()
                && !player.at_end()
                && position < clip_duration
                && file.aligned.is_some_and(|(_, last)| {
                    now.saturating_duration_since(last) >= Duration::from_millis(750)
                })
                && (position - player.position()).abs() > 0.24;
            if player.ready()
                && !player.is_busy()
                && !self.playback.seek_pending()
                && (needs_seek || drifted)
            {
                match player
                    .set_paused(true)
                    .and_then(|()| player.seek(position, now))
                {
                    Ok(()) => file.aligned = Some((revision, now)),
                    Err(error) => problem = Some(error),
                }
            }
            busy |= player.is_busy();
            settled &= player.ready()
                && !player.is_busy()
                && file.aligned.is_some_and(|(applied, _)| applied == revision);
            paused &= player.is_paused();
        }

        if !busy && let Some(step) = &self.playback.step {
            self.playback
                .finish_step(step_position.unwrap_or(step.fallback));
            ctx.request_repaint();
        }
        if settled
            && paused
            && self.playback.step.is_none()
            && let Some(direction) = self.playback.take_step()
        {
            let mut next = (position + direction.offset(fps)).max(0.0);
            if duration > 0.0 {
                next = next.min(duration);
            }
            if let Some((reference, _)) = reference {
                for pane in &mut self.panes {
                    let Some(file) = pane
                        .file_mut()
                        .filter(|file| file.visible && file.video().is_some())
                    else {
                        continue;
                    };
                    if let Some(player) = &mut file.player
                        && let Err(error) = player.step(direction, now)
                    {
                        problem = Some(error);
                    }
                }
                self.playback.step = Some(Step {
                    reference,
                    fallback: next,
                });
                busy = true;
            } else {
                self.playback.finish_step(next);
                ctx.request_repaint();
            }
        }

        let running = self.playback.wants_clock() && (self.playback.is_running() || settled);
        self.playback.set_running(running, now);
        let audible = (!self.playback.muted)
            .then(|| {
                self.panes
                    .iter()
                    .enumerate()
                    .filter(|(_, pane)| {
                        pane.file()
                            .and_then(FileMedia::visible_video)
                            .is_some_and(|(media, player)| media.audio && !player.at_end())
                    })
                    .min_by_key(|(index, _)| *index != self.active)
                    .map(|(_, pane)| pane.id)
            })
            .flatten();
        for pane in &mut self.panes {
            let id = pane.id;
            let Some(file) = pane
                .file_mut()
                .filter(|file| file.visible && file.video().is_some())
            else {
                continue;
            };
            let Some(player) = &mut file.player else {
                continue;
            };
            let has_time = file
                .metadata
                .as_ref()
                .and_then(|media| media.duration)
                .is_none_or(|end| position < end);
            let run = running
                && player.ready()
                && !player.is_busy()
                && !player.at_end()
                && has_time
                && file.aligned.is_some_and(|(applied, _)| applied == revision);
            if let Err(error) = player
                .set_speed(self.playback.speed())
                .and_then(|()| player.set_paused(!run))
                .and_then(|()| player.set_muted(Some(id) != audible))
            {
                problem = Some(error);
            }
        }
        if let Some(problem) = problem {
            self.notice = Some(format!("Playback: {problem}"));
        }
        if busy || (settled && !paused && !running) {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if running {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn comparison(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        if self.panes.is_empty() {
            self.grids = Default::default();
            self.empty_state(ui, frame);
            return;
        }

        let bounds = ui.available_rect_before_wrap();
        if !bounds.is_positive() {
            return;
        }
        ui.allocate_rect(bounds, Sense::hover());
        let density = ui.ctx().pixels_per_point();
        let input_blocked = self.overlay.is_some()
            || self.pane_menu_open
            || ui.memory(|memory| memory.any_popup_open());
        if input_blocked {
            self.drag = None;
            self.wipe.grab_offset = None;
        }
        let divider_used = !input_blocked && self.wipe_input(ui, bounds, density);

        let mut regions = Vec::new();
        for index in self.visible_panes() {
            let pane = &self.panes[index];
            let rect = self
                .layout
                .pane_rect(bounds, index, self.panes.len(), density);
            if !rect.is_positive() {
                continue;
            }
            regions.push(Region {
                index,
                rect,
                clip: if self.layout == LayoutMode::Wipe {
                    self.wipe.clip(rect, index, density)
                } else {
                    rect
                },
                source_size: pane.size(),
            });
        }
        if !input_blocked && !divider_used {
            self.viewport_input(ui, &regions);
        } else {
            self.key_zoom = 1.0;
        }

        if self.view.preset().is_none()
            && let Some(region) = regions.iter().find(|region| region.index == self.active)
            && let Some(size) = region.source_size
        {
            let fit = (self.view.pixel_scale(region.rect, size, density) * 100.0)
                .round()
                .max(1.0) as u32;
            if self.fit_percent != fit {
                self.fit_percent = fit;
                ui.ctx().request_repaint();
            }
        }

        let mut used_grids = [[false; 2]; GRID_SIZES.len()];
        self.pane_menu_open = false;
        let mut menu_action = None;
        for region in regions {
            let rect = region.rect;
            let clip = region.clip;
            if !clip.is_positive() {
                continue;
            }
            let pane = &self.panes[region.index];
            let painter = ui.painter().with_clip_rect(clip);
            let px = Pixels::for_painter(&painter);
            px.fill(&painter, clip, 0.0, VOID);
            let response = ui.interact(clip, ui.id().with(("pane-menu", pane.id)), Sense::click());
            let image = region.source_size.map(|size| {
                let filter = self.filter.at(self.view.pixel_scale(rect, size, density));
                (self.view.frame(rect, size, density), filter)
            });
            match (&pane.source, image) {
                (Source::Sample(_), Some((image, filter))) => {
                    let slot = usize::from(filter == TextureFilter::Nearest);
                    used_grids[pane.grid][slot] = true;
                    let options = if slot == 1 {
                        TextureOptions::NEAREST
                    } else {
                        TextureOptions::LINEAR
                    };
                    let texture = self.grids[pane.grid][slot]
                        .get_or_insert_with(|| load_grid(ui.ctx(), pane.grid, options));
                    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    painter.image(texture.id(), image, uv, Color32::WHITE);
                }
                (Source::File(file), Some((image, filter)))
                    if file
                        .player
                        .as_ref()
                        .is_some_and(|player| player.paint(&painter, image, filter)) => {}
                (Source::File(file), _) if file.error.is_some() => {
                    paint_status(&painter, clip, file.error.as_deref().unwrap_or_default())
                }
                _ => paint_status(&painter, clip, "Loading media…"),
            }
            let close = region.close_button();
            let right_aligned = self.layout == LayoutMode::Wipe && region.index != self.wipe.left;
            paint_info(&painter, pane, clip, close, right_aligned);

            if self.overlay.is_none() {
                if response.secondary_clicked() {
                    self.active = region.index;
                }
                if let Some(action) =
                    pane_menu(&response, pane.local_path().is_some(), self.panes.len() > 1)
                {
                    menu_action = Some((pane.id, action));
                }
                self.pane_menu_open |= response.context_menu_opened();
            }

            if let Some(close) = close {
                let id = response.id.with("close");
                let button = ui.interact(close, id, Sense::click());
                let show = response.contains_pointer()
                    || ui.rect_contains_pointer(clip)
                    || button.has_focus();
                let opacity = ui.ctx().animate_bool_with_time(id.with("fade"), show, 0.14);
                if opacity > 0.0 {
                    let highlighted = button.hovered() || button.has_focus();
                    let (fill, edge, icon) = if highlighted {
                        (OBSIDIAN, SMOKE, PAPER)
                    } else {
                        (badge_fill(), GRAPHITE, MIST)
                    };
                    painter.add(px.outlined(
                        close,
                        CONTROL_RADIUS,
                        fill.gamma_multiply(opacity),
                        edge.gamma_multiply(opacity),
                    ));
                    paint_cross(&painter, close.center(), icon.gamma_multiply(opacity));
                }
                if button.on_hover_text("Close pane").clicked() {
                    // egui has yet to paint this frame's callbacks. Keep the GL target alive.
                    self.pending_close = Some(CloseAction::Pane(pane.id));
                    ui.ctx().request_repaint();
                }
            }
        }
        if self.layout == LayoutMode::Wipe {
            let x = self.wipe.divider(bounds, density);
            draw_wipe(ui, bounds, x, density, self.wipe.grab_offset.is_some());
        }
        if let Some((id, action)) = menu_action {
            match action {
                PaneMenu::Reveal => {
                    if let Some(path) = self
                        .panes
                        .iter()
                        .find(|pane| pane.id == id)
                        .and_then(Pane::local_path)
                        && let Err(error) = reveal_in_explorer(path)
                    {
                        self.notice =
                            Some(format!("Could not reveal the file in Explorer. {error}"));
                    }
                }
                PaneMenu::CloseOthers => self.pending_close = Some(CloseAction::Others(id)),
            }
            ui.ctx().request_repaint();
        }
        for (grid, used) in self.grids.iter_mut().zip(used_grids) {
            for (texture, visible) in grid.iter_mut().zip(used) {
                if !visible {
                    *texture = None;
                }
            }
        }
    }

    fn show_overlay(&mut self, ctx: &Context) {
        let Some(overlay) = self.overlay else { return };
        let screen = ctx.screen_rect();
        let backdrop = egui::Area::new(Id::new("overlay-backdrop"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                let painter = ui.painter();
                Pixels::for_painter(painter).fill(painter, rect, 0.0, VOID.gamma_multiply(0.65));
                response.clicked()
            });
        let title = match overlay {
            Overlay::Properties => "Properties",
            Overlay::Shortcuts => "Keyboard Shortcuts",
        };
        let mut open = true;
        let width = (screen.width() - 64.0).clamp(120.0, 460.0);
        egui::Window::new(title)
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .frame(Frame::none())
            .show(ctx, |ui| {
                theme::surface(ui, CARD_RADIUS, OBSIDIAN, SMOKE, Margin::same(16.0), |ui| {
                    ui.set_width(width);
                    let px = Pixels::for_painter(ui.painter());
                    let (heading, _) =
                        ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), Sense::hover());
                    ui.painter().text(
                        px.point(heading.left_center()),
                        Align2::LEFT_CENTER,
                        title,
                        theme::display_title(20.0),
                        PAPER,
                    );
                    let close = Rect::from_center_size(
                        heading.right_center() - vec2(14.0, 0.0),
                        Vec2::splat(28.0),
                    );
                    let close = px.rect(close);
                    let response =
                        ui.interact(close, ui.id().with("dismiss-overlay"), Sense::click());
                    let active = response.hovered() || response.has_focus();
                    ui.painter().add(px.outlined(
                        close,
                        CONTROL_RADIUS,
                        if active { CARBON } else { Color32::TRANSPARENT },
                        if active { SMOKE } else { GRAPHITE },
                    ));
                    paint_cross(
                        ui.painter(),
                        close.center(),
                        if active { PAPER } else { MIST },
                    );
                    if response.on_hover_text("Close (Esc)").clicked() {
                        open = false;
                    }
                    ScrollArea::vertical()
                        .max_height((screen.height() - 106.0).max(64.0))
                        .show(ui, |ui| match overlay {
                            Overlay::Properties => {
                                if let Some(pane) = self.panes.get(self.active) {
                                    file_properties(ui, pane);
                                }
                            }
                            Overlay::Shortcuts => shortcuts_card(ui),
                        });
                });
            });
        if !open || backdrop.inner {
            self.overlay = None;
        }
    }
}

fn pane_menu(response: &egui::Response, local_file: bool, multiple: bool) -> Option<PaneMenu> {
    let mut action = None;
    response.context_menu(|ui| {
        if ui
            .add_enabled(local_file, Button::new("Reveal in Explorer"))
            .clicked()
        {
            action = Some(PaneMenu::Reveal);
            ui.close_menu();
        }
        if ui
            .add_enabled(multiple, Button::new("Close Others"))
            .clicked()
        {
            action = Some(PaneMenu::CloseOthers);
            ui.close_menu();
        }
    });
    action
}

fn explorer_selection_arg(path: &Path) -> std::io::Result<OsString> {
    if !path.is_absolute()
        || path
            .as_os_str()
            .encode_wide()
            .any(|ch| matches!(ch, 0 | 34))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Expected an absolute Windows file path.",
        ));
    }
    // Explorer's legacy parser needs the path quoted separately from the switch.
    let mut argument = OsString::from("/select,\"");
    argument.push(path);
    argument.push("\"");
    Ok(argument)
}

fn reveal_in_explorer(path: &Path) -> std::io::Result<()> {
    if !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "The file is no longer available.",
        ));
    }
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "The Windows directory is unavailable.",
            )
        })?;
    Command::new(root.join("explorer.exe"))
        .raw_arg(explorer_selection_arg(path)?)
        .spawn()?;
    Ok(())
}

fn section_card(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    let width = (ui.available_width() - 26.0).max(0.0);
    theme::surface(ui, CARD_RADIUS, CARBON, SMOKE, Margin::same(12.0), |ui| {
        ui.set_width(width);
        ui.label(RichText::new(title).font(theme::semibold(14.0)).color(BONE));
        ui.add_space(2.0);
        contents(ui);
    });
}

fn shortcuts_card(ui: &mut Ui) {
    for (section, rows) in [
        (
            "Comparison",
            &[
                ("Side-by-Side / Stacked / Tabbed", &["1", "2", "3"][..]),
                (
                    "Switch tabs or rotate the wipe pair",
                    &["Tab", "Shift+Tab"][..],
                ),
                ("Toggle wipe mode", &["W"][..]),
                ("Zoom", &["Scroll", "+", "−"][..]),
                ("Pan", &["Left drag", "Middle drag"][..]),
                ("Fit to pane", &["F", "R", "0"][..]),
                ("Cycle Auto, Nearest and Linear filtering", &["P"][..]),
            ][..],
        ),
        (
            "Playback",
            &[
                ("Play or pause", &["Space"][..]),
                ("Previous or next frame", &[",", "."][..]),
                ("Decrease or increase playback speed", &["[", "]"][..]),
                ("Mute or unmute", &["M"][..]),
            ][..],
        ),
        (
            "Files and help",
            &[
                ("Paste files or an image", &["Ctrl+V"][..]),
                ("Properties for the active file", &["I"][..]),
                ("Show keyboard shortcuts", &["?", "F1"][..]),
                ("Close the overlay", &["Esc"][..]),
            ][..],
        ),
    ] {
        section_card(ui, section, |ui| {
            let key_width = 147.0_f32.min(ui.available_width() * 0.44);
            let description_width = (ui.available_width() - key_width - 10.0).max(1.0);
            egui::Grid::new(section)
                .min_col_width(1.0)
                .spacing(vec2(10.0, 6.0))
                .show(ui, |ui| {
                    for &(description, keys) in rows {
                        ui.allocate_ui_with_layout(
                            vec2(key_width, 20.0),
                            Layout::left_to_right(Align::Center).with_main_wrap(true),
                            |ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                                for key in keys {
                                    theme::surface(
                                        ui,
                                        TAG_RADIUS,
                                        VOID,
                                        GRAPHITE,
                                        Margin::symmetric(5.0, 2.0),
                                        |ui| {
                                            ui.label(RichText::new(*key).monospace().size(11.0));
                                        },
                                    );
                                }
                            },
                        );
                        ui.allocate_ui_with_layout(
                            vec2(description_width, 20.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.add(egui::Label::new(description).wrap());
                            },
                        );
                        ui.end_row();
                    }
                });
        });
    }
}

fn frame_rate_label(rate: f64) -> String {
    let rate = format!("{rate:.3}");
    format!("{} fps", rate.trim_end_matches('0').trim_end_matches('.'))
}

fn file_properties(ui: &mut Ui, pane: &Pane) {
    let metadata = pane.file().and_then(|file| file.metadata.as_ref());
    let resolution = metadata
        .and_then(|media| media.resolution)
        .map(|[width, height]| format!("{width} × {height}"))
        .or_else(|| {
            matches!(pane.source, Source::Sample(_)).then(|| {
                let [width, height] = GRID_SIZES[pane.grid];
                format!("{width} × {height}")
            })
        });
    let fps = metadata
        .and_then(|media| media.frame_rate)
        .map(frame_rate_label);
    section_card(ui, "File", |ui| {
        property_rows(
            ui,
            "file-properties",
            &[
                ("Name", Some(pane.name().as_ref())),
                ("Location", Some(pane.location().as_ref())),
            ],
        );
    });
    section_card(ui, "Media", |ui| {
        property_rows(
            ui,
            "media-properties",
            &[
                ("Resolution", resolution.as_deref()),
                ("Frame Rate", fps.as_deref()),
                ("Codec", metadata.and_then(|media| media.codec.as_deref())),
                (
                    "Container",
                    metadata.and_then(|media| media.container.as_deref()),
                ),
            ],
        );
    });
}

fn property_rows(ui: &mut Ui, id: &str, rows: &[(&str, Option<&str>)]) {
    let width = (ui.available_width() - 88.0).max(80.0);
    let row_height = ui.text_style_height(&egui::TextStyle::Body);
    egui::Grid::new(id)
        .min_col_width(80.0)
        .spacing(vec2(8.0, 8.0))
        .show(ui, |ui| {
            for &(label, value) in rows {
                ui.label(RichText::new(label).color(FOG));
                ui.allocate_ui_with_layout(
                    vec2(width, row_height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.add(egui::Label::new(value.unwrap_or("—")).wrap());
                    },
                );
                ui.end_row();
            }
        });
}

fn badge_fill() -> Color32 {
    VOID.gamma_multiply(0.82)
}

fn paint_info(painter: &egui::Painter, pane: &Pane, rect: Rect, close: Option<Rect>, right: bool) {
    let px = Pixels::for_painter(painter);
    let padding = vec2(8.0, 4.0);
    let left = rect.left() + 8.0;
    let right_edge = close.map_or(rect.right() - 8.0, |button| button.left() - 6.0);
    let max_width = right_edge - left - 2.0 * padding.x;
    if max_width <= 0.0 || rect.height() < 28.0 {
        return;
    }
    let name = filename_galley(painter, pane.name().as_ref(), max_width, MIST, pane_font());
    let size = name.size() + 2.0 * padding;
    let corner = pos2(
        if right { right_edge - size.x } else { left },
        rect.top() + 6.0,
    );
    let badge = Rect::from_min_size(corner, size);
    painter.add(px.outlined(badge, PILL_RADIUS, badge_fill(), GRAPHITE));
    painter.galley(px.point(corner + padding), name, MIST);
}

fn draw_wipe(ui: &Ui, bounds: Rect, x: f32, density: f32, dragging: bool) {
    let painter = ui.painter().with_clip_rect(bounds);
    let px = Pixels::new(density);
    let x = px.snap(x);
    px.solid(
        &painter,
        Rect::from_min_max(pos2(x, bounds.top()), pos2(x + px.one(), bounds.bottom())),
        BONE,
    );
    let center = px.point(pos2(x, bounds.center().y));
    let hovered = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .is_some_and(|point| point.distance(center) <= WIPE_HANDLE_RADIUS + 3.0)
    });
    let active = dragging || hovered;
    let handle = Rect::from_center_size(center, Vec2::splat(2.0 * WIPE_HANDLE_RADIUS));
    painter.add(px.outlined(
        handle,
        PILL_RADIUS,
        OBSIDIAN,
        if active { BONE } else { SMOKE },
    ));
    let arrows = if active { PAPER } else { MIST };
    for sign in [-1.0, 1.0] {
        painter.add(egui::Shape::convex_polygon(
            vec![
                px.point(center + vec2(9.0 * sign, 0.0)),
                px.point(center + vec2(3.0 * sign, -4.0)),
                px.point(center + vec2(3.0 * sign, 4.0)),
            ],
            arrows,
            Stroke::NONE,
        ));
    }
}

fn paint_status(painter: &egui::Painter, rect: Rect, message: &str) {
    let text = painter.layout(
        message.into(),
        FontId::proportional(13.0),
        FOG,
        (rect.width() - 24.0).max(1.0),
    );
    let px = Pixels::for_painter(painter);
    painter.galley(px.point(rect.center() - text.size() * 0.5), text, FOG);
}

impl eframe::App for FrameDiff {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        VOID.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, _ctx: &Context, input: &mut egui::RawInput) {
        if !input.dropped_files.is_empty() {
            let dropped = std::mem::take(&mut input.dropped_files);
            self.add_files(dropped.into_iter().map(|file| file.path));
        }
        if !input.focused {
            self.tab_held = false;
        }

        // Handle comparison tabs before egui interprets Tab as focus navigation.
        input.events.retain(|event| {
            let Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if !pressed {
                self.tab_held = false;
                return false;
            }
            if modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd {
                return true;
            }
            if self.overlay.is_some() {
                return false;
            }
            if !std::mem::replace(&mut self.tab_held, true) {
                if !matches!(self.layout, LayoutMode::Tabbed | LayoutMode::Wipe) {
                    self.select_layout(LayoutMode::Tabbed);
                } else if !self.panes.is_empty() {
                    let count = self.panes.len();
                    let base = if self.layout == LayoutMode::Wipe {
                        self.wipe.left
                    } else {
                        self.active
                    };
                    let index = if modifiers.shift {
                        (base + count - 1) % count
                    } else {
                        (base + 1) % count
                    };
                    self.select_tab(index);
                }
            }
            false
        });
    }

    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        theme::update_dpi(ctx);
        if let Some(action) = self.pending_close.take() {
            self.apply_close(action);
        }
        if self.shortcuts(ctx) {
            self.paste();
        }
        self.toolbar(ctx, frame);
        if matches!(self.layout, LayoutMode::Tabbed | LayoutMode::Wipe) && !self.panes.is_empty() {
            self.tabs(ctx);
        }
        self.update_media(ctx);
        let now = Instant::now();
        if let Some(longest) = self.longest_video() {
            let duration = longest.duration.unwrap_or(0.0);
            let fps = longest.frame_rate.unwrap_or(25.0);
            if !self.playback.playing && duration > 0.0 && self.playback.position(now) > duration {
                self.playback.scrub(duration, false);
            }
            self.playback_bar(ctx, duration, now);
            self.synchronize(ctx, duration, fps, now);
        } else {
            self.playback.set_running(false, now);
            if !self
                .panes
                .iter()
                .filter_map(Pane::file)
                .any(|file| file.metadata.is_none() && file.error.is_none())
            {
                let muted = self.playback.muted;
                let speed = self.playback.speed();
                self.playback = Playback::default();
                self.playback.muted = muted;
                self.playback.set_speed(speed, now);
            }
        }
        if self.skipped != 0 || self.notice.is_some() {
            TopBottomPanel::bottom("file-status").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(notice) = &self.notice {
                        ui.label(notice);
                    }
                    if self.skipped != 0 {
                        ui.label(format!(
                            "Skipped {} unavailable paths or folders.",
                            self.skipped
                        ));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Dismiss").clicked() {
                            self.skipped = 0;
                            self.notice = None;
                        }
                    });
                });
            });
        }
        CentralPanel::default()
            .frame(Frame::none().fill(GRAPHITE))
            .show(ctx, |ui| {
                if self.panes.is_empty() {
                    Pixels::for_painter(ui.painter()).fill(ui.painter(), ui.max_rect(), 0.0, VOID);
                }
                self.comparison(ui, frame);
            });
        self.show_overlay(ctx);
        self.update_title(ctx);

        if ctx.input(|input| !input.raw.hovered_files.is_empty()) {
            let painter =
                ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("drop-target")));
            let px = Pixels::for_painter(&painter);
            let rect = ctx.screen_rect().shrink(6.0);
            painter.add(px.outlined(rect, CARD_RADIUS, VOID.gamma_multiply(0.83), SMOKE));
            painter.text(
                px.point(rect.center()),
                Align2::CENTER_CENTER,
                "Drop to add files",
                theme::display_title(25.0),
                PAPER,
            );
        }
    }
    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        self.panes.clear();
        self.media = None;
    }
}

#[cfg(test)]
mod tests {
    use eframe::App;

    use super::*;

    fn painted_labels(output: egui::FullOutput) -> Vec<(String, bool)> {
        let mut shapes: Vec<_> = output.shapes.into_iter().map(|shape| shape.shape).collect();
        let mut labels = Vec::new();
        while let Some(shape) = shapes.pop() {
            match shape {
                egui::Shape::Vec(children) => shapes.extend(children),
                egui::Shape::Text(text) => {
                    labels.push((text.galley.text().to_owned(), text.galley.elided))
                }
                _ => {}
            }
        }
        labels
    }

    #[test]
    fn header_centers_the_modes_when_wide_and_wraps_them_below_on_smaller_windows() {
        let origin = pos2(12.0, 8.0);
        let [leading, modes, tools] = header_regions(origin, 1128.0);
        assert_eq!(modes.center().x, origin.x + 564.0);
        assert_eq!(tools.right(), origin.x + 1128.0);
        assert_eq!(modes.top(), leading.top());
        assert!(leading.right() < modes.left() && modes.right() < tools.left());

        let [leading, modes, tools] = header_regions(origin, 516.0);
        assert_eq!(modes.center().x, origin.x + 258.0);
        assert_eq!(tools.top(), leading.top());
        assert!(leading.right() < tools.left() && modes.top() > leading.bottom());

        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        for name in ["A.png", "B.png"] {
            app.add_pane(Source::Sample(name));
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(540.0, 320.0))),
            ..Default::default()
        };
        let labels = painted_labels(ctx.run(input, |ctx| {
            header_panel(ctx).show(ctx, |ui| assert!(!app.header_controls(ui)));
        }));
        for label in [
            "+ Open",
            "Auto",
            "Side-by-Side",
            "Stacked",
            "Tabbed",
            "Wipe",
            "Fit · 100% ▾",
            "Properties",
            "Shortcuts",
            "Clear All",
        ] {
            assert!(
                labels.iter().any(|(text, elided)| text == label && !elided),
                "{labels:?}"
            );
        }
    }

    #[test]
    fn empty_state_stays_centered_and_renders_all_actions_at_the_minimum_window_width() {
        let ctx = Context::default();
        theme::install(&ctx);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(540.0, 224.0));
        let card = empty_card(screen);
        assert_eq!(card.center(), screen.center());
        assert!(card.width() < screen.width() && card.height() < screen.height());
        let layout_text = painted_labels(ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| assert!(draw_empty_state(ui).is_none()));
            },
        ));
        for label in [
            "Drop files to compare",
            "Open Files",
            "Paste from Clipboard (Ctrl+V)",
            "Load Test Grids",
        ] {
            assert!(
                layout_text
                    .iter()
                    .any(|(text, elided)| text == label && !elided),
                "{layout_text:?}"
            );
        }
    }

    #[test]
    fn shortcut_card_stays_open_on_inside_click_and_dismisses_on_backdrop_click() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        app.overlay = Some(Overlay::Shortcuts);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(540.0, 320.0));
        let mut run = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| app.show_overlay(ctx),
            );
            app.overlay.is_some()
        };
        let click = |pos| {
            let mut events = vec![Event::PointerMoved(pos)];
            events.extend([true, false].map(|pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }));
            events
        };
        assert!(run(Vec::new()));
        assert!(run(click(screen.center())));
        assert!(!run(click(pos2(4.0, 4.0))));
    }

    #[test]
    fn truncated_filename_fits_before_the_inline_close_button() {
        let ctx = Context::default();
        let tab = Rect::from_min_size(Pos2::ZERO, vec2(148.0, CONTROL_HEIGHT));
        let (filename, close) = tab_items(tab);
        assert_eq!(filename.right(), close.left());
        assert!(tab.contains_rect(close));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(LayerId::background());
            let width = filename.width() - 12.0;
            let label = filename_galley(
                &painter,
                "A particularly long comparison filename.jpeg",
                width,
                MIST,
                pane_font(),
            );
            assert!(label.elided);
            assert!(label.size().x <= width + 1.0);
        });
    }

    #[test]
    fn visual_readouts_keep_display_precision_and_scrub_bounds() {
        assert_eq!(zoom_readout(None, 75), "Fit · 75%");
        assert_eq!(zoom_readout(Some(0.25), 75), "25%");
        assert_eq!(frame_rate_label(24.0), "24 fps");
        assert_eq!(frame_rate_label(59.94), "59.94 fps");
        assert_eq!(transport_time(62.0, 125.0), "1:02 / 2:05");
        assert_eq!(transport_time(0.0, 0.0), "0:00 / —");
        let track = Rect::from_min_max(pos2(50.0, 0.0), pos2(250.0, 32.0));
        assert_eq!(scrub_time(track, 25.0, 160.0), 0.0);
        assert_eq!(scrub_time(track, 150.0, 160.0), 80.0);
        assert_eq!(scrub_time(track, 300.0, 160.0), 160.0);
    }

    #[test]
    fn video_controls_fit_in_one_row_at_the_minimum_window_width() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(540.0, 320.0));
        let labels = painted_labels(ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                app.playback_bar(ctx, 125.0, Instant::now());
            },
        ));
        for label in ["Play", "‹", "›", "0:00 / 2:05", "1× ▾", "Unmute"] {
            assert!(
                labels.iter().any(|(text, elided)| text == label && !elided),
                "{labels:?}"
            );
        }
    }

    fn send_key(app: &mut FrameDiff, ctx: &Context, key: Key, modifiers: egui::Modifiers) {
        let mut input = egui::RawInput {
            events: [true, false]
                .map(|pressed| Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .into(),
            ..Default::default()
        };
        app.raw_input_hook(ctx, &mut input);
        let _ = ctx.run(input, |ctx| {
            app.shortcuts(ctx);
        });
    }

    #[test]
    fn wipe_uses_two_clips_of_one_view_and_tab_rotates_the_pair() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        app.select_layout(LayoutMode::Stacked);
        app.add_pane(Source::Sample("A.png"));
        send_key(&mut app, &ctx, Key::W, egui::Modifiers::NONE);
        assert!(app.layout == LayoutMode::Stacked);
        for name in ["B.png", "C.png"] {
            app.add_pane(Source::Sample(name));
        }
        app.active = 1;
        send_key(&mut app, &ctx, Key::W, egui::Modifiers::NONE);
        assert!(app.layout == LayoutMode::Wipe);
        assert_eq!(app.visible_panes().collect::<Vec<_>>(), [1, 2]);

        let bounds = Rect::from_min_size(pos2(20.0, 30.0), vec2(400.0, 300.0));
        let density = 1.25;
        app.wipe.fraction = 0.25;
        let left = app.wipe.clip(bounds, 1, density);
        let right = app.wipe.clip(bounds, 2, density);
        assert_eq!(left.right(), right.left());
        assert_eq!(left.union(right), bounds);
        for index in app.visible_panes() {
            assert_eq!(
                app.layout
                    .pane_rect(bounds, index, app.panes.len(), density),
                bounds
            );
        }

        send_key(&mut app, &ctx, Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.wipe.left, 2);
        assert_eq!(app.visible_panes().collect::<Vec<_>>(), [0, 2]);
        send_key(&mut app, &ctx, Key::W, egui::Modifiers::NONE);
        assert!(app.layout == LayoutMode::Stacked);
    }

    #[test]
    fn wipe_divider_drag_updates_the_split_even_when_the_press_and_release_share_a_frame() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        for name in ["A.png", "B.png"] {
            app.add_pane(Source::Sample(name));
        }
        app.toggle_wipe();
        let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0));
        let button = |x, pressed| Event::PointerButton {
            pos: pos2(x, 100.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let input = egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![button(202.0, true), button(302.0, false)],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| assert!(app.wipe_input(ui, bounds, 1.0)));
        });
        assert_eq!(app.wipe.divider(bounds, 1.0), 300.0);
        assert!(app.wipe.grab_offset.is_none());
    }

    #[test]
    fn bracket_shortcuts_adjust_the_shared_speed_only_for_video() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        let now = Instant::now();
        assert!(app.viewer_shortcut(Key::OpenBracket, false, now));
        assert_eq!(app.playback.speed(), 1.0);
        assert!(!app.viewer_shortcut(Key::OpenBracket, true, now));
        assert_eq!(app.playback.speed(), 0.75);
        assert!(!app.viewer_shortcut(Key::CloseBracket, true, now));
        assert_eq!(app.playback.speed(), 1.0);
    }

    #[test]
    fn close_others_keeps_the_selected_pane_and_its_title() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        for name in ["A.png", "B.png", "C.png"] {
            app.add_pane(Source::Sample(name));
        }
        app.select_layout(LayoutMode::Wipe);
        let keep = app.panes[1].id;
        app.apply_close(CloseAction::Others(keep));
        assert_eq!(app.panes.len(), 1);
        assert_eq!(app.panes[app.active].id, keep);
        assert!(app.layout == LayoutMode::SideBySide);

        let output = ctx.run(egui::RawInput::default(), |ctx| app.update_title(ctx));
        assert!(output.viewport_output[&egui::ViewportId::ROOT].commands.iter().any(|command|
            matches!(command, egui::ViewportCommand::Title(title) if title == "B.png — FrameDiff")));
        app.apply_close(CloseAction::Pane(keep));
        let output = ctx.run(egui::RawInput::default(), |ctx| app.update_title(ctx));
        assert!(output.viewport_output[&egui::ViewportId::ROOT].commands.iter().any(|command|
            matches!(command, egui::ViewportCommand::Title(title) if title == "FrameDiff")));
    }

    #[test]
    fn shortcut_overlay_opens_without_media_and_closes_with_question_mark() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        send_key(&mut app, &ctx, Key::F1, egui::Modifiers::NONE);
        assert!(app.overlay == Some(Overlay::Shortcuts));
        send_key(&mut app, &ctx, Key::Num2, egui::Modifiers::NONE);
        assert!(app.layout == LayoutMode::SideBySide);
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.show_overlay(ctx));
        send_key(&mut app, &ctx, Key::Questionmark, egui::Modifiers::SHIFT);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn explorer_selection_keeps_spaces_and_commas_inside_the_path_quotes() {
        let path = Path::new(r"C:\my media\sample, ü.png");
        assert_eq!(
            explorer_selection_arg(path).unwrap(),
            r#"/select,"C:\my media\sample, ü.png""#
        );
        assert!(explorer_selection_arg(Path::new(r#"C:\bad"name.png"#)).is_err());
    }

    #[test]
    fn split_panes_leave_one_physical_pixel_between_them() {
        let bounds = Rect::from_min_size(pos2(3.2, 3.2), vec2(491.0, 332.0));
        for density in [1.0, 1.25, 2.0] {
            let first = LayoutMode::SideBySide.pane_rect(bounds, 1, 3, density);
            let next = LayoutMode::SideBySide.pane_rect(bounds, 2, 3, density);
            assert!(((next.left() - first.right()) * density - 1.0).abs() < 0.0001);
            let first = LayoutMode::Stacked.pane_rect(bounds, 1, 3, density);
            let next = LayoutMode::Stacked.pane_rect(bounds, 2, 3, density);
            assert!(((next.top() - first.bottom()) * density - 1.0).abs() < 0.0001);
        }
    }

    #[test]
    fn clipboard_shortcut_uses_the_key_even_without_a_text_paste_event() {
        let ctx = Context::default();
        let mut app = FrameDiff::new(&ctx, Vec::new(), None);
        let input = egui::RawInput {
            events: vec![Event::Key {
                key: Key::V,
                physical_key: Some(Key::V),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| assert!(app.shortcuts(ctx)));
    }

    #[test]
    fn dropped_paths_append_to_cli_paths_in_order() {
        let ctx = Context::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut app = FrameDiff::new(&ctx, vec![root.join("Cargo.toml")], None);
        let mut input = egui::RawInput {
            dropped_files: vec![
                egui::DroppedFile {
                    path: Some(root.join("SPEC.md")),
                    ..Default::default()
                },
                egui::DroppedFile {
                    path: Some(root.into()),
                    ..Default::default()
                },
                egui::DroppedFile {
                    path: Some(root.join("AGENTS.md")),
                    ..Default::default()
                },
                egui::DroppedFile::default(),
            ],
            ..Default::default()
        };

        app.raw_input_hook(&ctx, &mut input);

        assert_eq!(
            app.panes.iter().map(Pane::name).collect::<Vec<_>>(),
            ["Cargo.toml", "SPEC.md", "AGENTS.md"]
        );
        assert_eq!(app.skipped, 2);
        assert!(input.dropped_files.is_empty());
    }
}

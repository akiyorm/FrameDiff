#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clipboard;
mod media;
mod playback;
mod viewport;

use std::path::PathBuf;

fn window_icon() -> egui::IconData {
    let image = image::load_from_memory_with_format(
        include_bytes!("../assets/icon/icon3.ico"),
        image::ImageFormat::Ico,
    )
    .expect("embedded FrameDiff icon must be a valid ICO")
    .into_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result {
    let paths = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1152.0, 720.0])
            .with_min_inner_size([540.0, 320.0])
            .with_drag_and_drop(true)
            .with_icon(window_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "FrameDiff",
        options,
        Box::new(move |creation| {
            Ok(Box::new(app::FrameDiff::new(
                &creation.egui_ctx,
                paths,
                creation.gl.clone(),
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_window_icon_decodes_to_visible_rgba() {
        let icon = super::window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
        assert!(
            icon.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
    }
}

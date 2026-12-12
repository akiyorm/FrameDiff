use std::path::PathBuf;

use arboard::{Clipboard, Error, ImageData};
use tempfile::{Builder, TempPath};

pub enum Paste {
    Files(Vec<PathBuf>),
    Image(TempPath),
}

pub fn read() -> Result<Option<Paste>, String> {
    let mut clipboard = Clipboard::new().map_err(|error| error.to_string())?;
    match clipboard.get().file_list() {
        Ok(paths) if !paths.is_empty() => return Ok(Some(Paste::Files(paths))),
        Ok(_) | Err(Error::ContentNotAvailable) => {}
        Err(error) => return Err(error.to_string()),
    }

    let image = match clipboard.get_image() {
        Ok(image) => image,
        Err(Error::ContentNotAvailable) => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    write_image(image).map(|path| Some(Paste::Image(path)))
}

fn write_image(image: ImageData<'_>) -> Result<TempPath, String> {
    let width = u32::try_from(image.width).map_err(|error| error.to_string())?;
    let height = u32::try_from(image.height).map_err(|error| error.to_string())?;
    let mut file = Builder::new()
        .prefix("framediff-")
        .suffix(".png")
        .tempfile()
        .map_err(|error| error.to_string())?;

    // Send pasted images through the same decode, metadata and GPU path as disk images.
    let mut encoder = png::Encoder::new(file.as_file_mut(), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer
        .write_image_data(&image.bytes)
        .map_err(|error| error.to_string())?;
    writer.finish().map_err(|error| error.to_string())?;
    Ok(file.into_temp_path())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::BufReader};

    #[test]
    fn clipboard_image_preserves_pixels_and_releases_its_temporary_file() {
        let pixels = [245, 20, 70, 255, 55, 132, 232, 128];
        let image = write_image(ImageData {
            width: 2,
            height: 1,
            bytes: (&pixels[..]).into(),
        })
        .unwrap();
        let path = image.to_path_buf();
        {
            let decoder = png::Decoder::new(BufReader::new(File::open(&path).unwrap()));
            let mut reader = decoder.read_info().unwrap();
            let mut decoded = [0; 8];
            let frame = reader.next_frame(&mut decoded).unwrap();
            assert_eq!((frame.width, frame.height), (2, 1));
            assert_eq!(decoded, pixels);
        }
        drop(image);
        assert!(!path.exists());
    }
}

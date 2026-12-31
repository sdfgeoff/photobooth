use eframe::egui::ColorImage;
use image::{ImageDecoder, ImageReader};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, time::SystemTime};
use std::{io::Write, path::PathBuf};

fn archive_dir() -> std::io::Result<PathBuf> {
    let dir = match std::env::var_os("SNAPBOOTH_DIR").filter(|d| !d.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => std::env::home_dir()
            .ok_or_else(|| std::io::Error::other("Set SNAPBOOTH_DIR"))?
            .join("Pictures/Snapbooth"),
    };
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    Ok(dir)
}

fn save(dir: &std::path::Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_millis();
    let suffix = if bytes.starts_with(&[255, 216]) {
        ".jpg"
    } else {
        ".arw"
    };
    let mut file = tempfile::Builder::new()
        .prefix(&format!("snap-{stamp}-"))
        .suffix(suffix)
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    let path = file.into_temp_path().keep()?;
    eprintln!("Saved {}", path.display());
    Ok(path)
}

#[derive(Clone)]
pub enum Mode {
    Demo(Option<PathBuf>),
    Usb,
}

pub struct Shot {
    path: Option<PathBuf>,
}

impl Mode {
    pub fn capture(
        &self,
        live: Option<crate::preview::Preview>,
    ) -> Result<(Shot, ColorImage), String> {
        let mut shot = Shot { path: None };
        match self {
            Mode::Demo(path) => shot.path = path.clone(),
            Mode::Usb => {
                let dir = archive_dir().map_err(|e| e.to_string())?;
                let mut cam = live.ok_or("No camera")?.camera()?;
                let mut files = vec![];
                let result = cam.capture_into(
                    &sony_camera_ptp::CaptureOptions::default()
                        .with_hold(std::time::Duration::from_millis(250))
                        .with_timeout(Some(std::time::Duration::from_secs(6))),
                    &mut files,
                );
                for file in files {
                    let path = save(&dir, &file.data).map_err(|e| e.to_string())?;
                    if !file.taken_before_capture
                        && file.data.starts_with(&[255, 216])
                        && shot.path.is_none()
                    {
                        shot.path = Some(path);
                    }
                }
                result.map_err(|e| e.to_string())?;
                if shot.path.is_none() {
                    return Err("No new JPEG. Select JPEG on camera".into());
                }
            }
        }
        let preview = if let Some(path) = &shot.path {
            let mut decoder = ImageReader::open(path)
                .map_err(|e| e.to_string())?
                .into_decoder()
                .map_err(|e| e.to_string())?;
            let orientation = decoder.orientation().map_err(|e| e.to_string())?;
            let mut photo =
                image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
            photo.apply_orientation(orientation);
            let rgb = photo.thumbnail(1600, 1200).into_rgb8();
            ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw())
        } else {
            // A landscape test card for a paper-free rehearsal.
            let mut data = Vec::new();
            for y in 0..400i32 {
                for x in 0..600i32 {
                    data.extend_from_slice(&if y > 315 - (x - 445).abs() / 3 {
                        [24, 61, 67]
                    } else if y > 258 - (x - 150).abs() / 4 {
                        [59, 118, 117]
                    } else if (x - 365).pow(2) + (y - 135).pow(2) < 68 * 68 {
                        [255, 236, 165]
                    } else {
                        [247, 148 + (y / 5) as u8, 118]
                    });
                }
            }
            ColorImage::from_rgb([600, 400], &data)
        };
        Ok((shot, preview))
    }

    pub fn print(&self, shot: Shot) -> Result<(), String> {
        if let Mode::Usb = self {
            crate::printer::print(shot.path.as_deref().ok_or("Missing photo")?)?;
        }
        Ok(())
    }
}

#[test]
fn preserves_every_frame() {
    let dir = tempfile::tempdir_in(".").unwrap();
    let data = [255, 216, 0, 1];
    let a = save(dir.path(), &data).unwrap();
    let b = save(dir.path(), &data).unwrap();
    assert_ne!(a, b);
    for p in [a, b] {
        assert_eq!(std::fs::read(p).unwrap(), data);
    }
}

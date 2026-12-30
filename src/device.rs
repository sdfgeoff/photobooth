use eframe::egui::ColorImage;
use image::{ImageDecoder, ImageReader};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, time::SystemTime};
use std::{path::PathBuf, process::Command};

fn archive_file() -> std::io::Result<PathBuf> {
    let dir = match std::env::var_os("SNAPBOOTH_DIR").filter(|d| !d.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => std::env::home_dir()
            .ok_or_else(|| std::io::Error::other("Set SNAPBOOTH_DIR"))?
            .join("Pictures/Snapbooth"),
    };
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_millis();
    // Reserve a unique filename before triggering the shutter. Keep it even
    // if decoding, printing or a later stage of the transfer fails.
    let file = tempfile::Builder::new()
        .prefix(&format!("snap-{stamp}-"))
        .suffix(".jpg")
        .tempfile_in(&dir)?;
    Ok(file.into_temp_path().keep()?)
}

#[derive(Clone)]
pub enum Mode {
    Demo(Option<PathBuf>),
    Usb(String),
}

pub struct Shot {
    path: Option<PathBuf>,
}

fn checked(command: &mut Command) -> Result<(), String> {
    let status = command.status().map_err(|e| format!("{command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?}: {status}"))
    }
}

impl Mode {
    pub fn capture(&self) -> Result<(Shot, ColorImage), String> {
        let mut shot = Shot { path: None };
        match self {
            Mode::Demo(path) => shot.path = path.clone(),
            Mode::Usb(_) => {
                let path =
                    archive_file().map_err(|e| format!("Cannot prepare photo archive: {e}"))?;
                eprintln!("Saving {}", path.display());
                let result = checked(
                    Command::new("timeout")
                        .args([
                            "-k",
                            "2",
                            "25",
                            "gphoto2",
                            "--capture-image-and-download",
                            "--force-overwrite",
                            "--filename",
                        ])
                        .arg(&path),
                );
                if path.metadata().is_ok_and(|m| m.len() == 0) {
                    let _ = std::fs::remove_file(&path);
                    return Err(result
                        .err()
                        .unwrap_or_else(|| "Camera returned an empty file".into()));
                }
                result?;
                shot.path = Some(path);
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
        if let Mode::Usb(queue) = self {
            let path = shot.path.as_ref().ok_or("Missing photo")?;
            checked(
                Command::new("timeout")
                    .args([
                        "-k",
                        "2",
                        "15",
                        "lp",
                        "-d",
                        queue,
                        "-n",
                        "1",
                        "-o",
                        "fit-to-page",
                        "--",
                    ])
                    .arg(path),
            )?;
        }
        Ok(())
    }
}

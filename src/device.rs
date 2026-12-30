use eframe::egui::ColorImage;
use image::{ImageDecoder, ImageReader};
use std::{path::PathBuf, process::Command};
use tempfile::TempDir;

#[derive(Clone)]
pub enum Mode {
    Demo(Option<PathBuf>),
    Usb(String),
}

pub struct Shot {
    path: Option<PathBuf>,
    _session: Option<TempDir>,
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
        let mut shot = Shot {
            path: None,
            _session: None,
        };
        match self {
            Mode::Demo(path) => shot.path = path.clone(),
            Mode::Usb(_) => {
                let dir = tempfile::Builder::new()
                    .prefix(".snapbooth-")
                    .tempdir_in(".")
                    .map_err(|e| e.to_string())?;
                let path = dir.path().join("photo.jpg");
                checked(
                    Command::new("timeout")
                        .args([
                            "-k",
                            "2",
                            "25",
                            "gphoto2",
                            "--capture-image-and-download",
                            "--filename",
                        ])
                        .arg(&path),
                )?;
                shot.path = Some(path);
                shot._session = Some(dir);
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

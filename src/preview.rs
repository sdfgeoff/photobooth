use eframe::egui::*;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

type FrameSlot = Arc<Mutex<Option<ColorImage>>>;

pub struct Preview {
    child: Child,
    pixels: FrameSlot,
    texture: Option<TextureHandle>,
    last_frame: Instant,
}

impl Preview {
    pub fn start() -> std::io::Result<Self> {
        let mut child = Command::new("gphoto2")
            .args(["--capture-movie", "--stdout"])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stream = BufReader::new(child.stdout.take().unwrap());
        let pixels = FrameSlot::default();
        let slot = pixels.clone();
        thread::spawn(move || {
            // gphoto2 sends concatenated JPEGs. Only retain the newest decoded frame.
            let mut bytes = Vec::new();
            while let Ok(1..) = stream.read_until(0xd9, &mut bytes) {
                if bytes.len() > 8 * 1024 * 1024 {
                    break;
                }
                if !bytes.ends_with(&[0xff, 0xd9]) {
                    continue;
                }
                if let Ok(img) =
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)
                {
                    let rgb = img.into_rgb8();
                    let frame =
                        ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], &rgb);
                    *slot.lock().unwrap() = Some(frame);
                }
                bytes.clear();
            }
        });
        Ok(Self {
            child,
            pixels,
            texture: None,
            last_frame: Instant::now(),
        })
    }

    pub fn frame(&mut self, ctx: &Context) -> Option<&TextureHandle> {
        if let Some(img) = self.pixels.lock().unwrap().take() {
            self.last_frame = Instant::now();
            match &mut self.texture {
                Some(tex) => tex.set(img, TextureOptions::LINEAR),
                None => self.texture = Some(ctx.load_texture("live", img, TextureOptions::LINEAR)),
            }
        }
        self.texture.as_ref()
    }

    pub fn stalled(&self) -> bool {
        self.last_frame.elapsed() > Duration::from_secs(4)
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        // Allow gphoto2 to end the live session and release USB before capture.
        // We own the unreaped child, so its PID cannot have been reused.
        unsafe {
            libc::kill(self.child.id() as i32, libc::SIGINT);
        }
        for _ in 0..40 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

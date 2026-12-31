use eframe::egui::*;
use sony_camera_ptp::{
    transport::usb::{UsbOptions, UsbTransport},
    ConnectOptions, SonyCamera,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
type Camera = SonyCamera<UsbTransport>;
pub struct Preview {
    worker: Option<thread::JoinHandle<Result<Camera, String>>>,
    stop: Arc<AtomicBool>,
    pixels: Arc<Mutex<Option<ColorImage>>>,
    texture: Option<TextureHandle>,
    last_frame: Instant,
}
impl Preview {
    pub fn start() -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let pixels = Arc::new(Mutex::new(None));
        let slot = pixels.clone();
        let worker = thread::Builder::new().spawn(move || {
            let usb = UsbTransport::open_first(UsbOptions::default()).map_err(|e| e.to_string())?;
            let mut cam = SonyCamera::connect(
                usb,
                ConnectOptions::default().with_protocol(sony_camera_ptp::ProtocolRequest::V2),
            )
            .map_err(|e| e.to_string())?;
            while !done.load(Ordering::Acquire) {
                let jpeg = cam.live_view_frame().map_err(|e| e.to_string())?.jpeg;
                let rgb = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
                    .map_err(|e| e.to_string())?
                    .into_rgb8();
                let frame =
                    ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], &rgb);
                *slot.lock().unwrap() = Some(frame);
            }
            Ok(cam)
        })?;
        Ok(Self {
            worker: Some(worker),
            stop,
            pixels,
            texture: None,
            last_frame: Instant::now(),
        })
    }
    pub fn camera(mut self) -> Result<Camera, String> {
        self.stop.store(true, Ordering::Release);
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| "Preview worker failed")?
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
    pub fn ready(&self) -> bool {
        self.texture.is_some()
    }
    pub fn report_failure(mut self) {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            if let Ok(Err(e)) = self.worker.take().unwrap().join() {
                eprintln!("Camera: {e}");
            }
        }
    }
    pub fn stalled(&self) -> bool {
        self.last_frame.elapsed() > Duration::from_secs(6)
            || self.worker.as_ref().is_some_and(|h| h.is_finished())
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

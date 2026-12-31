mod device;
mod preview;
mod printer;
use device::{Mode, Shot};
use eframe::egui::*;
use std::{
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

enum Screen {
    Ready,
    Countdown(Instant),
    Capture(JoinHandle<Result<(Shot, ColorImage), String>>),
    Review(Option<Shot>, TextureHandle, Instant),
    Printing(JoinHandle<Result<(), String>>),
    Message(&'static str, Instant),
}
struct Booth {
    sample: Option<TextureHandle>,
    mode: Mode,
    screen: Screen,
    live: Option<preview::Preview>,
    retry: Instant,
}

const MINT: Color32 = Color32::from_rgb(138, 240, 199);
const INK: Color32 = Color32::from_rgb(15, 27, 32);

fn button(ui: &mut Ui, rect: Rect, label: &str, primary: bool) -> bool {
    let (bg, fg) = if primary {
        (MINT, INK)
    } else {
        (Color32::from_rgb(46, 65, 73), Color32::WHITE)
    };
    ui.put(
        rect,
        Button::new(
            RichText::new(label)
                .size(
                    (rect.height() * 0.36)
                        .min(rect.width() / if label.contains('\n') { 4.2 } else { 6.5 }),
                )
                .color(fg)
                .strong(),
        )
        .fill(bg)
        .corner_radius(22),
    )
    .clicked()
}

struct Layout {
    image: Rect,
    shutter: Rect,
    retake: Rect,
    print: Rect,
    side: bool,
}

fn layout(r: Rect) -> Layout {
    let center = r.center();
    let height = (r.height() * 0.14).clamp(52., 104.);
    if r.aspect_ratio() >= 1.48 {
        // Use the spare width beside a 3:2 frame for the controls.
        let rail = (r.width() - 1.5 * r.height()).max((r.width() * 0.15).clamp(174., 320.));
        let width = (rail - 24.).min(340.);
        let x = r.right() - rail * 0.5;
        let h = (height * 302. / width).max(height).min(r.height() * 0.40);
        let shutter_h = (height * 1.25 * 400. / width).min(r.height() * 0.46);
        let size = vec2(width, h);
        Layout {
            side: true,
            image: Rect::from_min_max(r.min, pos2(r.right() - rail, r.bottom())),
            shutter: Rect::from_center_size(pos2(x, center.y), vec2(width, shutter_h)),
            retake: Rect::from_center_size(pos2(x, center.y - h * 0.5 - 8.), size),
            print: Rect::from_center_size(pos2(x, center.y + h * 0.5 + 8.), size),
        }
    } else {
        let width = (r.width() * 0.9).min(620.);
        let size = vec2(width * 0.5 - 8., height);
        let y = r.bottom() - height * 0.625 - 8.;
        Layout {
            side: false,
            image: Rect::from_min_max(r.min, pos2(r.right(), y - height * 0.625 - 8.)),
            shutter: Rect::from_center_size(
                pos2(center.x, y),
                vec2(width.min(400.), height * 1.25),
            ),
            retake: Rect::from_center_size(pos2(center.x - width * 0.25 - 4., y), size),
            print: Rect::from_center_size(pos2(center.x + width * 0.25 + 4., y), size),
        }
    }
}

fn draw_frame(ui: &Ui, area: Rect, tex: &TextureHandle) {
    let size = tex.size_vec2();
    let scale = (area.size() / size).min_elem().max(0.);
    ui.painter().image(
        tex.id(),
        Rect::from_center_size(area.center(), size * scale),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}

impl Booth {
    fn tick(&mut self, now: Instant) {
        self.screen = match &self.screen {
            Screen::Countdown(end) if now >= *end => {
                let mode = self.mode.clone();
                let live = self.live.take();
                Screen::Capture(thread::spawn(move || mode.capture(live)))
            }
            Screen::Review(_, _, end) | Screen::Message(_, end) if now >= *end => Screen::Ready,
            _ => return,
        };
    }
    fn update_ui(&mut self, ctx: &Context, now: Instant) {
        self.tick(now);
        if matches!(&self.screen,Screen::Capture(h) if h.is_finished())
            || matches!(&self.screen,Screen::Printing(h) if h.is_finished())
        {
            let until = now + Duration::from_secs(5);
            self.screen = match std::mem::replace(&mut self.screen, Screen::Ready) {
                Screen::Capture(h) => match h
                    .join()
                    .unwrap_or_else(|_| Err("Capture worker failed".into()))
                {
                    Ok((shot, pixels)) => Screen::Review(
                        Some(shot),
                        ctx.load_texture("review", pixels, TextureOptions::LINEAR),
                        now + Duration::from_secs(45),
                    ),
                    Err(e) => {
                        eprintln!("{e}");
                        Screen::Message(
                            if e.contains("autofocus") {
                                "Couldn’t focus. Try again."
                            } else {
                                "Camera error. Please try again."
                            },
                            until,
                        )
                    }
                },
                Screen::Printing(h) => match h
                    .join()
                    .unwrap_or_else(|_| Err("Print worker failed".into()))
                {
                    Ok(()) => Screen::Message(
                        if matches!(self.mode, Mode::Demo(_)) {
                            "Demo complete"
                        } else {
                            "Print complete"
                        },
                        until,
                    ),
                    Err(e) => {
                        eprintln!("{e}");
                        Screen::Message(
                            if e.contains("No paper") {
                                "Please load postcard paper"
                            } else {
                                "Please check the printer"
                            },
                            until,
                        )
                    }
                },
                _ => unreachable!(),
            };
        }
        if !matches!(self.screen, Screen::Ready) {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let show_live = matches!(self.mode, Mode::Usb)
            && matches!(self.screen, Screen::Ready | Screen::Countdown(_));
        if show_live {
            ctx.request_repaint_after(Duration::from_millis(33));
            if self.live.as_ref().is_some_and(|live| live.stalled()) {
                if let Some(live) = self.live.take() {
                    live.report_failure();
                }
            }
            if self.live.is_none() && now >= self.retry {
                self.retry = now + Duration::from_secs(2);
                self.live = preview::Preview::start()
                    .map_err(|e| eprintln!("Live view: {e}"))
                    .ok();
            }
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(INK))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let center = r.center();
                let panel = layout(r);
                if show_live {
                    if let Some(tex) = self.live.as_mut().and_then(|l| l.frame(ctx)) {
                        draw_frame(ui, panel.image, tex);
                    } else {
                        ui.painter().text(
                            panel.image.center(),
                            Align2::CENTER_CENTER,
                            "Connecting to camera…",
                            FontId::proportional(26.),
                            Color32::WHITE,
                        );
                    }
                } else if matches!(self.screen, Screen::Ready | Screen::Countdown(_))
                    && matches!(self.mode, Mode::Demo(_))
                {
                    let sample = self.sample.get_or_insert_with(|| {
                        let (_, frame) = self
                            .mode
                            .capture(None)
                            .unwrap_or_else(|_| Mode::Demo(None).capture(None).unwrap());
                        ctx.load_texture("sample", frame, TextureOptions::LINEAR)
                    });
                    draw_frame(ui, panel.image, sample);
                }
                let title = |s: &str, scale: f32| {
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        s,
                        FontId::proportional((r.width() / 18.).min(58.) * scale),
                        MINT,
                    );
                };
                if matches!(self.mode, Mode::Demo(_)) {
                    ui.painter().text(
                        if panel.side {
                            pos2(panel.shutter.center().x, r.top() + 10.)
                        } else {
                            r.center_top() + vec2(0., 10.)
                        },
                        Align2::CENTER_TOP,
                        "DEMO",
                        FontId::proportional(15.),
                        MINT,
                    );
                }
                match &mut self.screen {
                    Screen::Ready => {
                        let rect = panel.shutter;
                        let label = if panel.side {
                            "Take\nphoto"
                        } else {
                            "Take photo"
                        };
                        if (!show_live || self.live.as_ref().is_some_and(|l| l.ready()))
                            && button(ui, rect, label, true)
                        {
                            self.screen = Screen::Countdown(now + Duration::from_secs(5));
                            ctx.request_repaint();
                        }
                    }
                    Screen::Countdown(end) => {
                        let number = (*end - now).as_secs_f32().ceil().to_string();
                        ui.painter().text(
                            panel.shutter.center(),
                            Align2::CENTER_CENTER,
                            number,
                            FontId::proportional(panel.shutter.height().min(210.)),
                            MINT,
                        );
                    }
                    Screen::Capture(_) => title("Smile!", 1.),
                    Screen::Printing(_) => title("Printing…", 1.),
                    Screen::Message(msg, _) => title(msg, 0.95),
                    Screen::Review(shot, tex, _) => {
                        draw_frame(ui, panel.image, tex);
                        if button(ui, panel.retake, "Retake", false) {
                            self.screen = Screen::Countdown(now + Duration::from_secs(5));
                        } else if button(ui, panel.print, "Print", true) {
                            let mode = self.mode.clone();
                            let photo = shot.take().unwrap();
                            self.screen =
                                Screen::Printing(thread::spawn(move || mode.print(photo)));
                        }
                    }
                }
            });
    }
}

impl eframe::App for Booth {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.update_ui(ctx, Instant::now());
    }
}

fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [s] if s == "--demo" => Mode::Demo(None),
        [s, path] if s == "--demo" => Mode::Demo(Some(path.into())),
        [] => Mode::Usb,
        [s] if s == "--printer-status" => {
            if let Err(e) = printer::inspect() {
                eprintln!("{e}");
                std::process::exit(1)
            }
            return Ok(());
        }
        _ => {
            eprintln!("Usage: snapbooth [--demo [photo.jpg] | --printer-status]");
            std::process::exit(2)
        }
    };
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: ViewportBuilder::default().with_fullscreen(true),
        ..Default::default()
    };
    eframe::run_native(
        "Snapbooth",
        options,
        Box::new(move |_| {
            Ok(Box::new(Booth {
                sample: None,
                mode,
                screen: Screen::Ready,
                live: None,
                retry: Instant::now(),
            }))
        }),
    )
}

#[cfg(test)]
mod tests;

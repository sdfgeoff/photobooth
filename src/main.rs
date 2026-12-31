mod awake;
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
    confirming_exit: bool,
    sample: Option<TextureHandle>,
    mode: Mode,
    screen: Screen,
    live: Option<preview::Preview>,
    retry: Instant,
}

const MINT: Color32 = Color32::from_rgb(138, 240, 199);
const INK: Color32 = Color32::from_rgb(15, 27, 32);

fn button(ui: &mut Ui, rect: Rect, label: &str, primary: bool) -> bool {
    // Review buttons straddle the photo and the dark margins.
    let (bg, fg) = if primary {
        (MINT, INK)
    } else {
        (INK, Color32::WHITE)
    };
    ui.put(
        rect,
        Button::new(
            RichText::new(label)
                .size((rect.height() * 0.36).min(rect.width() / 6.5))
                .color(fg)
                .strong(),
        )
        .fill(bg)
        .stroke(Stroke::new(3., fg))
        .corner_radius(22),
    )
    .clicked()
}

struct Layout {
    image: Rect,
    shutter: Rect,
    retake: Rect,
    print: Rect,
}

// Keep navigation at the edges so it doesn't cover the middle of a group.
fn layout(r: Rect) -> Layout {
    let h = (r.height() * 0.14).clamp(52., 104.);
    let inset = (r.width().min(r.height()) * 0.035).min(32.);
    let size = vec2(((r.width() - 2. * inset - 16.) * 0.5).min(302.), h);
    let shutter_size = vec2((r.width() - 2. * inset).min(400.), h * 1.25);
    Layout {
        image: r,
        shutter: Rect::from_center_size(
            r.center_bottom() - vec2(0., inset + shutter_size.y / 2.),
            shutter_size,
        ),
        retake: Rect::from_min_size(r.left_bottom() + vec2(inset, -inset - h), size),
        print: Rect::from_min_size(r.right_bottom() - Vec2::splat(inset) - size, size),
    }
}

fn image_rect(area: Rect, size: Vec2, live: bool) -> Rect {
    let ratios = area.size() / size;
    // Fill the display for framing. Always fit the entire original on review.
    let scale = if live {
        ratios.max_elem()
    } else {
        ratios.min_elem()
    };
    Rect::from_center_size(area.center(), size * scale)
}

fn draw_frame(ui: &Ui, area: Rect, tex: &TextureHandle, live: bool) {
    ui.painter().with_clip_rect(area).image(
        tex.id(),
        image_rect(area, tex.size_vec2(), live),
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
        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        }) {
            self.confirming_exit = !self.confirming_exit;
            if matches!(self.screen, Screen::Countdown(_)) {
                self.screen = Screen::Ready;
            }
        }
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
                if self.confirming_exit {
                    ui.disable();
                }
                let r = ui.max_rect();
                let center = r.center();
                let panel = layout(r);
                if show_live {
                    if let Some(tex) = self.live.as_mut().and_then(|l| l.frame(ctx)) {
                        draw_frame(ui, panel.image, tex, true);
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
                    draw_frame(ui, panel.image, sample, true);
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
                match &mut self.screen {
                    Screen::Ready => {
                        let rect = panel.shutter;
                        let label = "Take photo";
                        if (!show_live || self.live.as_ref().is_some_and(|l| l.ready()))
                            && button(ui, rect, label, true)
                        {
                            self.screen = Screen::Countdown(now + Duration::from_secs(5));
                            ctx.request_repaint();
                        }
                    }
                    Screen::Countdown(end) => {
                        let number = (*end - now).as_secs_f32().ceil().to_string();
                        let radius = panel.shutter.height() * 0.5;
                        let at = panel.print.right_bottom() - Vec2::splat(radius);
                        ui.painter()
                            .circle_filled(at, radius, Color32::from_black_alpha(190));
                        ui.painter().text(
                            at,
                            Align2::CENTER_CENTER,
                            number,
                            FontId::proportional(radius * 1.5),
                            MINT,
                        );
                    }
                    Screen::Capture(_) => title("Smile!", 1.),
                    Screen::Printing(_) => title("Printing…", 1.),
                    Screen::Message(msg, _) => title(msg, 0.95),
                    Screen::Review(shot, tex, _) => {
                        draw_frame(ui, panel.image, tex, false);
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
                if matches!(self.mode, Mode::Demo(_)) {
                    let badge =
                        Rect::from_center_size(r.center_top() + vec2(0., 26.), vec2(76., 28.));
                    ui.painter()
                        .rect_filled(badge, 14, Color32::from_black_alpha(175));
                    ui.painter().text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        "DEMO",
                        FontId::proportional(15.),
                        MINT,
                    );
                }
            });
        if self.confirming_exit {
            let response = Modal::new(Id::new("exit"))
                .frame(Frame::NONE.fill(INK).corner_radius(24).inner_margin(24))
                .backdrop_color(Color32::from_black_alpha(172))
                .show(ctx, |ui| {
                    let width = (ctx.screen_rect().width() - 80.).clamp(240., 560.);
                    let (area, _) = ui.allocate_exact_size(vec2(width, 170.), Sense::hover());
                    ui.painter().text(
                        area.center_top() + vec2(0., 32.),
                        Align2::CENTER_CENTER,
                        "Are you sure you want to exit?",
                        FontId::proportional((width / 15.).min(32.)),
                        Color32::WHITE,
                    );
                    let size = vec2(width * 0.5 - 8., 78.);
                    if button(
                        ui,
                        Rect::from_min_size(area.left_bottom() - vec2(0., size.y), size),
                        "Cancel",
                        true,
                    ) {
                        self.confirming_exit = false;
                    }
                    if button(
                        ui,
                        Rect::from_min_size(area.max - size, size),
                        "Exit",
                        false,
                    ) {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            if response.backdrop_response.clicked() {
                self.confirming_exit = false;
            }
        }
    }
}

impl eframe::App for Booth {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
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
    let _awake = awake::hold();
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
                confirming_exit: false,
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

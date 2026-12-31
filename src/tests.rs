use super::*;

struct Harness(Booth, Context, Instant);
impl Harness {
    fn frame(&mut self, events: Vec<Event>) -> bool {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
            events,
            ..Default::default()
        };
        let output = self.1.run(input, |ctx| self.0.update_ui(ctx, self.2));
        output
            .viewport_output
            .values()
            .any(|v| v.commands.contains(&ViewportCommand::Close))
    }
    fn tap(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y);
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
    }
    fn advance(&mut self, seconds: u64) {
        self.2 += Duration::from_secs(seconds);
        self.frame(vec![]);
        for _ in 0..500 {
            if !matches!(self.0.screen, Screen::Capture(_) | Screen::Printing(_)) {
                return;
            }
            thread::sleep(Duration::from_millis(5));
            self.frame(vec![]);
        }
        panic!("worker timeout")
    }
}

#[test]
fn idle_review_and_camera_error_reset() {
    let mut h = Harness(
        Booth {
            confirming_exit: false,
            sample: None,
            mode: Mode::Demo(None),
            screen: Screen::Ready,
            live: None,
            retry: Instant::now(),
        },
        Context::default(),
        Instant::now(),
    );
    h.frame(vec![]);
    h.tap(512., 685.);
    h.advance(5);
    assert!(matches!(h.0.screen, Screen::Review(..)));
    h.advance(45);
    assert!(matches!(h.0.screen, Screen::Ready));
    h.0.mode = Mode::Demo(Some("missing.jpg".into()));
    h.tap(512., 685.);
    h.advance(5);
    assert!(matches!(
        h.0.screen,
        Screen::Message("Camera error. Please try again.", _)
    ));
    h.advance(5);
    assert!(matches!(h.0.screen, Screen::Ready));
}

#[test]
#[ignore = "Triggers one real shutter release and archives the original"]
fn sony_capture() {
    let now = Instant::now();
    let mut h = Harness(
        Booth {
            confirming_exit: false,
            sample: None,
            mode: Mode::Usb,
            screen: Screen::Ready,
            live: None,
            retry: now,
        },
        Context::default(),
        now,
    );
    h.frame(vec![]);
    let mut count = 0;
    for _ in 0..150 {
        thread::sleep(Duration::from_millis(100));
        h.2 = Instant::now();
        h.frame(vec![]);
        if let Some(tex) = h.0.live.as_mut().and_then(|l| l.frame(&h.1)) {
            if count == 0 {
                eprintln!("Live view {:?}", tex.size());
            }
            count += 1;
        }
        if count >= 3 && matches!(h.0.screen, Screen::Ready) {
            h.tap(512., 685.);
            assert!(matches!(h.0.screen, Screen::Countdown(_)));
        }
        if matches!(h.0.screen, Screen::Capture(_)) {
            break;
        }
    }
    let Screen::Capture(job) = h.0.screen else {
        panic!("No capture")
    };
    let (_, review) = job.join().unwrap().unwrap();
    eprintln!("Review thumbnail {:?}", review.size);
}

#[test]
fn retake_and_print() {
    let mut h = Harness(
        Booth {
            confirming_exit: false,
            sample: None,
            mode: Mode::Demo(None),
            screen: Screen::Ready,
            live: None,
            retry: Instant::now(),
        },
        Context::default(),
        Instant::now(),
    );
    h.frame(vec![]);
    h.tap(512., 685.);
    h.advance(5);
    h.tap(180., 690.);
    assert!(matches!(h.0.screen, Screen::Countdown(_)));
    h.advance(5);
    h.tap(845., 690.);
    h.tap(845., 690.);
    h.advance(0);
    assert!(matches!(h.0.screen, Screen::Message("Demo complete", _)));
    h.advance(5);
    assert!(matches!(h.0.screen, Screen::Ready));
}

#[test]
fn preview_fills_screen_and_review_fits() {
    for screen_size in [vec2(1920., 1080.), vec2(1024., 768.), vec2(800., 1280.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, screen_size);
        let p = layout(screen);
        for size in [vec2(1024., 680.), vec2(600., 400.)] {
            assert!(image_rect(p.image, size, true)
                .expand(0.01)
                .contains_rect(screen));
            assert!(screen
                .expand(0.01)
                .contains_rect(image_rect(p.image, size, false)));
        }
        for button in [p.shutter, p.retake, p.print] {
            assert!(screen.contains_rect(button));
            assert!(button.height() >= 100.);
        }
        assert!(!p.print.intersects(p.retake));
    }
}

#[test]
fn escape_requires_confirmation() {
    let now = Instant::now();
    let mut h = Harness(
        Booth {
            confirming_exit: false,
            sample: None,
            mode: Mode::Demo(None),
            screen: Screen::Ready,
            live: None,
            retry: now,
        },
        Context::default(),
        now,
    );
    let escape = |pressed| {
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    };
    h.frame(vec![]);
    h.tap(512., 685.);
    assert!(matches!(h.0.screen, Screen::Countdown(_)));
    assert!(!h.frame(escape(true)));
    h.frame(escape(false));
    assert!(h.0.confirming_exit);
    h.advance(6);
    assert!(matches!(h.0.screen, Screen::Ready));
    h.tap(368., 430.);
    assert!(!h.0.confirming_exit);
    assert!(!h.frame(escape(true)));
    h.frame(escape(false));
    assert!(!h.frame(escape(true)));
    h.frame(escape(false));
    assert!(!h.0.confirming_exit);
    assert!(!h.frame(escape(true)));
    h.frame(escape(false));
    h.frame(vec![]);
    let pos = pos2(655., 430.);
    let tap = |pressed| {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    };
    assert!(!h.frame(tap(true)));
    assert!(h.frame(tap(false)));
}

#[test]
#[ignore = "Requires an X11 session and systemd-logind"]
fn inhibit_x11_idle() {
    let (display, idle, _session) = crate::awake::hold();
    assert!(
        display.is_some(),
        "X11 did not accept the screen saver inhibitor"
    );
    assert!(idle.is_some(), "logind did not grant the idle inhibitor");
    std::thread::sleep(Duration::from_secs(4));
}

use super::*;
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

struct Harness(Booth, Context, Instant);
impl Harness {
    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
            events,
            ..Default::default()
        };
        let _ = self.1.run(input, |ctx| self.0.update_ui(ctx, self.2));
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
fn wired_rehearsal() {
    // Isolate the fake device commands and working directory in a child.
    if std::env::var_os("SNAPBOOTH_TEST_CHILD").is_none() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let root = dir.path().canonicalize().unwrap();
        image::RgbImage::new(300, 200)
            .save(root.join("test.jpg"))
            .unwrap();
        for (name, body) in [
            (
                "gphoto2",
                r#"test "$1" = --capture-image-and-download && test "$2" = --filenumber && test "$3" = 1 && test "$4" = --filename && test "$5" != "${5%.%03n.jpg}" && cp test.jpg "${5%.%03n.jpg}.001.jpg" && cp test.jpg "${5%.%03n.jpg}.002.jpg""#,
            ),
            (
                "lp",
                r#"test "$1" = -d && test "$2" = Booth && test "$4" = 1 && cmp test.jpg "$8" && echo printed >> jobs"#,
            ),
        ] {
            let path = root.join(name);
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        assert!(Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::wired_rehearsal"])
            .env("SNAPBOOTH_TEST_CHILD", "1")
            .env("SNAPBOOTH_DIR", root.join("event photos"))
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .current_dir(root)
            .status()
            .unwrap()
            .success());
        return;
    }
    let mut h = Harness(
        Booth {
            mode: Mode::Usb("Booth".into()),
            screen: Screen::Ready,
            live: None,
            retry: Instant::now(),
        },
        Context::default(),
        Instant::now(),
    );
    h.frame(vec![]);
    h.tap(512., 685.);
    h.advance(4);
    assert!(matches!(h.0.screen, Screen::Countdown(_)));
    h.advance(1);
    assert!(matches!(h.0.screen, Screen::Review(..)));
    h.tap(360., 690.);
    assert!(matches!(h.0.screen, Screen::Countdown(_)));
    h.advance(5);
    h.tap(670., 690.);
    h.tap(670., 690.);
    h.advance(0);
    assert!(matches!(h.0.screen, Screen::Message("Sent to printer", _)));
    assert_eq!(fs::read_to_string("jobs").unwrap(), "printed\n");
    h.advance(6);
    assert!(matches!(h.0.screen, Screen::Ready));
    h.tap(512., 685.);
    h.advance(5);
    h.advance(45);
    assert!(matches!(h.0.screen, Screen::Ready));
    fs::write("lp", "#!/bin/sh\nexit 1\n").unwrap();
    h.tap(512., 685.);
    h.advance(5);
    h.tap(670., 690.);
    h.advance(0);
    assert!(matches!(
        h.0.screen,
        Screen::Message("Please check the printer", _)
    ));
    let original = fs::read("test.jpg").unwrap();
    let files = fs::read_dir("event photos")
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(files.len(), 8);
    for entry in files {
        assert_eq!(entry.path().extension().unwrap(), "jpg");
        assert_eq!(fs::read(entry.path()).unwrap(), original);
    }
}

#[test]
fn idle_review_and_camera_error_reset() {
    let mut h = Harness(
        Booth {
            mode: Mode::Demo(None),
            screen: Screen::Ready,
            live: None,
            retry: Instant::now(),
        },
        Context::default(),
        Instant::now(),
    );
    h.frame(vec![]);
    h.tap(512., 384.);
    h.advance(5);
    assert!(matches!(h.0.screen, Screen::Review(..)));
    h.advance(45);
    assert!(matches!(h.0.screen, Screen::Ready));
    h.0.mode = Mode::Demo(Some("missing.jpg".into()));
    h.tap(512., 384.);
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
            mode: Mode::Usb(String::new()),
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

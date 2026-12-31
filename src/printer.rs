// Canon Raster3 postcard stream. Wire format documented in Gutenprint's
// backend_canonselphyneo.c, "Stream formats and readback codes".
use image::{imageops::FilterType, DynamicImage};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};
const W: u32 = 1248;
const H: u32 = 1872;

fn open() -> io::Result<File> {
    for entry in fs::read_dir("/sys/class/usbmisc")? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with("lp") {
            continue;
        }
        let interface = entry.path().join("device");
        let id = fs::read_to_string(interface.join("ieee1284_id")).unwrap_or_default();
        if !id.contains("MDL:SELPHY CP1500;") || !id.contains("CMD:Raster3;") {
            continue;
        }
        return OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(Path::new("/dev/usb").join(entry.file_name()));
    }
    Err(io::Error::other("CP1500 not found via Linux usblp"))
}

fn status(f: &mut File) -> io::Result<[u8; 12]> {
    let mut buf = [0u8; 64];
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        match f.read(&mut buf) {
            Ok(12) if buf[0] != 0x34 => return Ok(buf[..12].try_into().unwrap()),
            Ok(0) => return Err(io::Error::other("printer disconnected")),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => sleep(Duration::from_millis(15)),
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("printer status timed out"))
}
fn describe(s: [u8; 12]) -> &'static str {
    match (s[0], s[2], s[6]) {
        (_, 2 | 3, _) => "No paper",
        (_, 7, _) => "No ribbon",
        (_, 11, _) => "Paper jam",
        (_, 1..=255, _) => "Printer error",
        (1, 0, 0x11) => "Ready for postcard",
        (1, 0, 0x01) => "Idle, no paper cassette",
        (1, 0, _) => "Idle, check media",
        _ => "Printing",
    }
}
pub fn inspect() -> io::Result<()> {
    let mut f = open()?;
    for _ in 0..3 {
        let s = status(&mut f)?;
        println!("{} {s:02x?}", describe(s));
    }
    Ok(())
}

fn raster(photo: DynamicImage) -> Vec<u8> {
    let photo = if photo.width() > photo.height() {
        photo.rotate90()
    } else {
        photo
    };
    let rgb = photo.resize_to_fill(W, H, FilterType::Triangle).into_rgb8();
    let count = (W * H) as usize;
    let mut job = vec![0; 32 + count * 3];
    job[0] = 15;
    job[3] = 64;
    job[14] = 1;
    job[16] = 1;
    job[18] = b'P';
    job[23] = 1;
    job[24..28].copy_from_slice(&W.to_le_bytes());
    job[28..32].copy_from_slice(&H.to_le_bytes());
    for (i, pixel) in rgb.pixels().enumerate() {
        for plane in 0..3 {
            job[32 + plane * count + i] = 255 - pixel[plane];
        }
    }
    job
}
fn send(data: &[u8], expected_media: u8) -> io::Result<()> {
    let mut f = open()?;
    status(&mut f)?;
    let before = status(&mut f)?;
    if expected_media == 0x11 && (before[6] == 1 || matches!(before[2], 2 | 3)) {
        return Err(io::Error::other("No paper"));
    }
    if before[0] != 1 || before[2] != 0 || before[6] != expected_media {
        return Err(io::Error::other(format!(
            "Need idle printer with P cassette and ribbon: {before:02x?}"
        )));
    }
    let start = Instant::now();
    let mut left = data;
    while !left.is_empty() {
        if start.elapsed() > Duration::from_secs(30) {
            return Err(io::Error::other("USB write timed out"));
        }
        match f.write(&left[..left.len().min(8192)]) {
            Ok(0) => return Err(io::Error::other("USB write stopped")),
            Ok(n) => left = &left[n..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => sleep(Duration::from_millis(2)),
            Err(e) => return Err(e),
        }
    }
    eprintln!("Sent {} bytes", data.len());
    let mut previous = None;
    let mut started = false;
    for _ in 0..180 {
        let s = status(&mut f)?;
        if previous != Some(s) {
            eprintln!("SELPHY {s:02x?}");
            previous = Some(s);
        }
        if s[2] != 0 {
            return Err(io::Error::other(format!("{} ({:02x})", describe(s), s[2])));
        }
        if matches!(s[0], 2 | 4 | 8 | 16 | 32) {
            started = true;
        }
        if started && s[0] == 1 {
            return Ok(());
        }
        sleep(Duration::from_millis(500));
    }
    Err(io::Error::other("Print completion unknown"))
}
pub fn print(path: &Path) -> Result<(), String> {
    let mut decoder = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    use image::ImageDecoder;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    send(&raster(img), 0x11).map_err(|e| e.to_string())
}

#[test]
fn postcard() {
    let job = raster(DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        W,
        H,
        image::Rgb([255, 0, 128]),
    )));
    assert_eq!(job.len(), 7008800);
    assert_eq!(&job[24..32], &[224, 4, 0, 0, 80, 7, 0, 0]);
    assert_eq!(
        [job[32], job[32 + 2336256], job[32 + 4672512]],
        [0, 255, 127]
    );
}

#[test]
#[ignore = "Submits a physical test print"]
fn test_print() {
    let card = image::RgbImage::from_fn(W, H, |x, y| {
        image::Rgb([(x * 255 / W) as u8, (y * 255 / H) as u8, 160])
    });
    let err = send(&raster(DynamicImage::ImageRgb8(card)), 0x01).unwrap_err();
    assert_eq!(err.to_string(), "No paper (03)");
}

# Snapbooth

Run from a writable directory on Linux with a desktop and a working Vulkan or OpenGL driver. The included binary is for x86-64 Linux. If incompatible, rebuild with recent stable Rust using `cargo build --release --locked` and run `./target/release/snapbooth` in place of `./snapbooth`.

1. Try `./snapbooth --demo` or `./snapbooth --demo sample.jpg`. Demo never accesses either device. Escape exits.
2. Connect the Sony A7C by USB data cable. Select PC Remote over USB, JPEG only and computer as the save destination. Close other camera apps. Install gphoto2, GNU coreutils, CUPS and Gutenprint 5.3.5 or newer. Use a fresh directory and run `gphoto2 --auto-detect` then `gphoto2 --capture-image-and-download --filename check.jpg`. Check focus, framing and shutter delay. Use a fixed tripod and mark where to stand. Select Single Shot drive, Large JPEG and Original PC save size. USB live view runs while waiting and during countdown. The preview stops before a separate still capture. Review uses a thumbnail and printing uses the archived original. If a burst occurs, each frame gets a number and the first is used for review.
3. Connect the CP1500 by a second USB data cable. In CUPS (http://localhost:631/admin) select the local Gutenprint dye-sub USB device and CP1500 driver. Name the queue Booth and set the loaded paper size as default. Verify with `lpstat -v Booth`. If the USB device is missing, check for ipp-usb claiming the printer. See [driver release notes](https://wiki.linuxfromscratch.org/blfs/ticket/21235) and [IPP-over-USB issues](https://github.com/OpenPrinting/cups/discussions/994).
4. With Wi-Fi off, run `lp -d Booth -n 1 -o fit-to-page -- check.jpg`. This uses one sheet. Verify margins and orientation. The driver controls the final crop. The app uses the queue you specify, so verify that it is local.
5. Run `./snapbooth --printer Booth`. Tap Take photo for a five-second countdown. Retake starts a new countdown. Print submits one original JPEG. The screen resets after five seconds or after 45 seconds of inactivity on review. Disable screen lock and sleep for the event. Rehearse several times after a cold boot with Wi-Fi off.

“Sent to printer” means CUPS accepted the job. Check `lpstat -o Booth` before retrying after a timeout. Check terminal output for errors. No automatic retry.

## Photo archive

Every camera download goes straight to `~/Pictures/Snapbooth/` as a full-resolution JPEG with a timestamp and unique suffix. Retake, inactivity, print failure and exit all leave the originals in place. Demo mode saves nothing. To choose another directory, launch with `SNAPBOOTH_DIR="$HOME/Pictures/Event" ./snapbooth --printer Booth`.

Snapbooth reserves a unique filename prefix before firing the shutter. If the folder is unavailable, check the terminal for details. Interrupted transfers may leave partial files. Check free space before the event and let guests know retakes are saved too. There is no automatic cleanup.

Run `cargo test --locked` for simulated input and fake camera and print tests.

For a hardware test, close other camera apps and run `cargo test --locked sony_capture -- --ignored --nocapture`. This uses a simulated tap with the real camera, triggers the shutter and saves the photo without printing. Check JPEG dimensions in the archive. On the tested A7C, preview was 1024×680 and Large JPEG was 6000×4000.

# Snapbooth 0.4

One x86-64 Linux desktop executable. The app uses sony-camera-ptp for the A7C and sends Raster3 postcard jobs directly to a Canon SELPHY CP1500 using the Linux usblp kernel driver. No gphoto2, CUPS, Gutenprint, network or background service is required. The host still needs compatible glibc, a desktop with graphics drivers, and USB permissions.

1. Extract the archive and run `./snapbooth --demo` to rehearse without hardware. Optionally supply a JPEG after --demo. Escape opens an exit confirmation. Tap Exit to quit or Cancel to return. A second Escape also cancels. Opening the dialog stops a pending countdown.
2. Connect the Sony by USB in PC Remote mode. Select Single Shot, Large JPEG, Original PC transfer size and computer save destination. Mark a standing position, focus on it and switch to manual focus for predictable timing. Close other camera applications.
3. Connect the CP1500 by USB with P postcard cassette and matching ribbon. Check `./snapbooth --printer-status`. This reads status without printing. If denied, confirm the printer node with `cat /sys/class/usbmisc/lp0/device/ieee1284_id`. For that node, `sudo setfacl -m "u:$USER:rw" /dev/usb/lp0` grants access until disconnect. Adjust lp0 if needed. If there is no node, check the usblp kernel module and other USB printer services.
4. Run `./snapbooth` with no arguments. The button appears over the first live frame. Live view fills the screen and may crop the edges. Review fits the full photo. Tap Take photo, wait five seconds and choose Print or Retake. Review clears after 45 seconds. Each Print sends one job and waits for the printer to return to idle. Check the printer screen before retrying an interrupted job. There is no automatic retry or local print queue.

## Photos

Every downloaded original goes into `~/Pictures/Snapbooth/` with a unique filename, including retakes and unprinted images. Set `SNAPBOOTH_DIR` to change the directory. Check free space before the event. There is no automatic cleanup. The first new JPEG is used for review and printing. The printer image is generated from the original with EXIF orientation applied, rotated to portrait and centre cropped to fill 1248×1872 pixels. Test framing, colour and margins on paper before the event.

## Development

Use recent stable Rust. Run `cargo test --locked` for hardware-free tests and `cargo build --release --locked` for a local build. The optional `bash package.sh` builds an x86-64 Linux archive using cached crates and GNU binutils. The ignored sony_capture test triggers a real shutter release. The ignored test_print test deliberately sends a synthetic job with the paper cassette removed. Cancel that job before inserting paper.

## Persistent USB access

On a systemd-logind desktop run `./snapbooth --printer-status` as the booth user. If the printer or camera needs permission, install the included device-specific udev rule once on that computer from the source directory. The active local desktop user gets access when these devices connect.

```sh
sudo install -m 0644 70-snapbooth.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
```

Reconnect both USB cables and try again. No permission changes are needed if both devices already work. This rule does not apply to unattended system services or SSH-only sessions.

## Builds and releases

GitHub Actions checks formatting, runs the hardware-free tests and packages the Linux x86-64 executable on pull requests, pushes to main and manual runs. Download the `snapbooth-linux-x86_64` artifact from the workflow run. Extract the inner tarball with `tar -xzf snapbooth-linux-x86_64.tar.gz` to preserve the executable bit.

To publish a release, update the version in Cargo.toml and Cargo.lock, commit it and push a matching tag such as `v0.4.0`. The workflow rejects mismatched tags. After the build passes, it publishes the executable archive, optional USB rule, README and SHA256SUMS to GitHub Releases. Download all four files into one directory and run `sha256sum --check SHA256SUMS` to check integrity.

## Keeping the booth awake

While the window is open, Snapbooth asks X11 to suspend screen blanking and display power management, and systemd-logind to block idle sleep. It also requests desktop screensaver inhibition on Wayland where supported. These requests end when the process exits. Snapbooth leaves desktop timeout settings alone. Explicit suspend and lid-close actions are still available. Check terminal warnings if an inhibitor is unavailable.

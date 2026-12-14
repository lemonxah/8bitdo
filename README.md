# 8bitdo

A Rust configurator for the **8BitDo Ultimate 2 Wireless** on Linux. It talks to the controller over
`/dev/hidraw`, over the USB cable or the 2.4G dongle.

It is a port of 8bitdo-ultimate2-linux by Miguel Sanz
(MIT), which reverse-engineered the protocol. Its `docs/PROTOCOL.md` describes every command and record offset this
code uses. The JSON from `u2ctl dump` is the same as that tool's, so configs can be shared between the two.

Not affiliated with 8BitDo.

## Layout

| Crate | What |
|---|---|
| `crates/u2-core` | library: wire protocol, sysfs discovery, hidraw transport, device commands, 1592-byte config record ⇄ JSON |
| `crates/u2ctl` | command-line tool |
| `crates/u2gui` | desktop app (egui) |

## Build

```sh
cargo build --release
./target/release/u2ctl --help
```

If `u2ctl` reports *permission denied on /dev/hidrawN*, install the udev rule and replug the controller or dongle:

```sh
sudo install -m644 udev/70-8bitdo-u2.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --action=add --subsystem-match=hidraw
```

## Install

With `just`:

```sh
just install                     # build, then install u2gui and u2ctl on this PC
just install vivian              # build portably and install on Vivian's PC over ssh
just install-remote <host> [user]  # the same for any other PC
just uninstall                   # or: just uninstall vivian
```

The app goes in `/usr/bin`, its menu entry and icon in `/usr/share`, and the udev rule in `/etc/udev/rules.d/`, so
the install asks for sudo. Older per-user copies in `~/.local` are removed. Remote installs are built in a
`rust:bookworm` container with podman, so the binaries need only glibc 2.35 (Ubuntu 22.04, Debian 12, Fedora 36 or
newer). Vivian's address and account name are set at the top of the `justfile`; override the account with
`just vivian_user=<name> install vivian`.

## Desktop app

```sh
cargo run --release -p u2gui
```

It finds the controller on its own, through the cable or the 2.4G dongle, and reconnects when the controller is
switched on, docked or unplugged. Edit any of the three profiles (button mapping, sticks and triggers, vibration,
lights, motion), then press **Sync**. Only the changed bytes are written, and they are read back to verify.
The status bar shows the battery; the controller reports no charging flag, so "charging" appears once the
percentage rises and clears about four minutes after it stops rising. Over the USB cable it always charges.
Pressed buttons, sticks and triggers show live while the window has focus. Pull LT or RT on the Vibration tab to
feel each motor.

The controller shows the lights of its active profile; switch profiles with the profile button below Home. Light
colours are written as soon as you change them, and the light effect changes right away. Square toggles motion and
Star cycles the lights; both are handled by the controller itself.

Before every write, the whole config is saved to `~/.local/share/u2ctl/backups/`. **Backups…** restores any of them.

## Command line

```sh
u2ctl list                       # detected devices
u2ctl info                       # firmware, mode, active profile, controller battery
u2ctl backup orig.bin            # raw backup: do this before any write
u2ctl dump -o cfg.json           # configuration as JSON
u2ctl apply cfg.json -n          # show what would change
u2ctl apply cfg.json             # write the changed bytes, save to flash, verify
u2ctl new-slot 0 --name Linux    # make profile slot 0 a custom profile with the app's defaults
u2ctl theme hotwheel             # active LED theme: dynamic | hotwheel | custom | off
u2ctl battery                    # battery of the controller behind the 2.4G dongle
u2ctl keys                       # show buttons, sticks and triggers live (30 s)
u2ctl waybar                     # print the battery as Waybar JSON whenever it changes
u2ctl restore orig.bin           # write a backup back
```

`apply` and `new-slot` only write the bytes that changed; every other byte stays exactly as read from the
controller.

The controller must be awake and off the charging dock: on the dock it drops its link to the dongle, and `u2ctl`
says so.

## Tests

```sh
cargo test
```

The device tests run against an in-memory emulation of the controller firmware, so no hardware is needed.
`tests/parity.rs` checks the record decoder and encoder byte for byte against fixtures produced by the original
Python tool.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use serde_json::json;
use u2_core::charge::Charge;
use u2_core::discovery::Roots;
use u2_core::protocol::{CFG_SIZE, PID_DONGLE, PID_WIRED, Theme, VID, product_name};
use u2_core::{Device, record};

#[derive(Parser)]
#[command(
    name = "u2ctl",
    version,
    about = "Configure the 8BitDo Ultimate 2 Wireless on Linux"
)]
struct Cli {
    #[arg(
        short,
        long,
        global = true,
        help = "hidraw node of the config interface (default: auto-detect)"
    )]
    device: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = "List detected 8BitDo devices")]
    List,
    #[command(about = "Firmware version, gamepad mode and active profile")]
    Info,
    #[command(about = "Battery of the controller behind the 2.4G dongle")]
    Battery,
    #[command(about = "Show the buttons, sticks and triggers live, as the controller reports them")]
    Keys {
        #[arg(
            short,
            long,
            default_value_t = 30,
            help = "stop after this many seconds"
        )]
        seconds: u64,
    },
    #[command(about = "Read the configuration as JSON")]
    Dump {
        #[arg(short, long, help = "write to this file instead of stdout")]
        output: Option<PathBuf>,
    },
    #[command(about = "Write an edited JSON configuration back (only changed fields)")]
    Apply {
        file: PathBuf,
        #[arg(short = 'n', long, help = "show what would change without writing")]
        dry_run: bool,
    },
    #[command(
        name = "new-slot",
        about = "Turn profile slot 0-2 into a custom profile with the official app's defaults"
    )]
    NewSlot {
        #[arg(value_parser = clap::value_parser!(u8).range(0..3))]
        slot: u8,
        #[arg(long, default_value = "Linux")]
        name: String,
        #[arg(short = 'n', long, help = "show what would change without writing")]
        dry_run: bool,
    },
    #[command(about = "Show or set the active LED theme")]
    Theme {
        #[arg(value_parser = ["dynamic", "hotwheel", "custom", "off"])]
        name: Option<String>,
    },
    #[command(
        about = "Keep printing the controller's battery as Waybar JSON, one line per change (empty while absent)"
    )]
    Waybar,
    #[command(about = "Save the raw configuration record to a file")]
    Backup { file: PathBuf },
    #[command(about = "Write a raw configuration record back from a backup")]
    Restore { file: PathBuf },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("u2ctl: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    if let Cmd::List = cli.cmd {
        list();
        return Ok(());
    }
    if let Cmd::Waybar = cli.cmd {
        return waybar(cli.device.as_deref());
    }
    let mut dev = Device::open(cli.device.as_deref())?;
    if let Some(w) = &dev.warning {
        eprintln!("warning: {w}");
    }
    if !matches!(cli.cmd, Cmd::Info) {
        require_controller(&mut dev)?;
    }
    match cli.cmd {
        Cmd::List | Cmd::Waybar => unreachable!(),
        Cmd::Info => info(&mut dev),
        Cmd::Battery => battery(&mut dev),
        Cmd::Keys { seconds } => keys(&mut dev, seconds),
        Cmd::Dump { output } => dump(&mut dev, output.as_deref()),
        Cmd::Apply { file, dry_run } => {
            let text =
                fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
            let doc: Value = serde_json::from_str(&text)
                .with_context(|| format!("parsing {}", file.display()))?;
            apply(&mut dev, |_| Ok(doc), dry_run)
        }
        Cmd::NewSlot {
            slot,
            name,
            dry_run,
        } => apply(
            &mut dev,
            |cur| {
                let mut doc = record::decode(cur)?;
                record::default_slot(&mut doc, usize::from(slot), &name)?;
                Ok(doc)
            },
            dry_run,
        ),
        Cmd::Theme { name } => theme(&mut dev, name.as_deref()),
        Cmd::Backup { file } => backup(&mut dev, &file),
        Cmd::Restore { file } => restore(&mut dev, &file),
    }
}

fn list() {
    let roots = Roots::default();
    let found = roots.find_devices();
    for d in &found {
        let poll = d.usb_dir.as_deref().and_then(|u| roots.find_input_node(u));
        println!(
            "{}  {VID:04x}:{:04x}  {}  poll={}",
            d.hidraw.display(),
            d.pid,
            product_name(d.pid),
            poll.map_or_else(|| "none".to_string(), |p| p.display().to_string())
        );
    }
    let dinput = roots.find_dinput();
    if let Some(p) = &dinput {
        println!(
            "{}  {VID:04x}:6012  Ultimate 2 Wireless (DInput gamepad, no config channel)",
            p.display()
        );
    }
    if found.is_empty() && dinput.is_none() {
        println!("no 8BitDo device found");
    }
}

fn firmware(v: u16) -> String {
    format!("{:.2}", f64::from(v) / 100.0)
}

fn mode_name(mode: u16) -> &'static str {
    match mode {
        0 => "Switch",
        1 => "Android",
        3 => "Windows/XInput",
        _ => "?",
    }
}

fn slot_name(slot: u16) -> String {
    match slot {
        0..=2 => format!("profile {}", slot + 1),
        3 => "default".to_string(),
        _ => "?".to_string(),
    }
}

const NOT_CONNECTED: &str = "no controller is connected to the 2.4G dongle (switch it on, or lift it off the charging dock)";

fn behind_dongle_but_absent(dev: &mut Device) -> Result<bool> {
    Ok(dev.pid == PID_DONGLE && dev.pad_connected()? == Some(false))
}

fn require_controller(dev: &mut Device) -> Result<()> {
    if behind_dongle_but_absent(dev)? {
        bail!(NOT_CONNECTED);
    }
    Ok(())
}

fn info(dev: &mut Device) -> Result<()> {
    let i = dev.info()?.context("no answer from controller")?;
    println!(
        "device      {} ({VID:04x}:{:04x} {})",
        dev.path.display(),
        dev.pid,
        product_name(dev.pid)
    );
    let beta = if i.beta != 0 {
        format!(" beta {}", i.beta)
    } else {
        String::new()
    };
    println!("firmware    {}{beta}", firmware(i.firmware));
    println!(
        "report pid  0x{:04x} ({})",
        i.device_pid,
        product_name(i.device_pid)
    );
    if behind_dongle_but_absent(dev)? {
        println!("controller  not connected");
        return Ok(());
    }
    let cfg = dev.read_config()?;
    let mode = record::gamepad_mode(&cfg).unwrap_or_default();
    let slot = record::cur_slot(&cfg).unwrap_or_default();
    println!("mode        {mode} ({})", mode_name(mode));
    println!("slot        {slot} ({})", slot_name(slot));
    if let Some(p) = dev.pad_status()? {
        println!(
            "controller  firmware {}, battery {}%, colorway {}",
            firmware(p.firmware),
            p.battery,
            p.edition
        );
    }
    Ok(())
}

fn keys(dev: &mut Device, seconds: u64) -> Result<()> {
    require_controller(dev)?;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let mut last: Option<Vec<u8>> = None;
    let mut answered = false;
    while std::time::Instant::now() < end {
        if let Some(k) = dev.keys()? {
            answered = true;
            if last.as_ref() != Some(&k.raw) {
                let raw: Vec<String> = k.raw.iter().map(|b| format!("{b:02x}")).collect();
                println!(
                    "{}  buttons={:08x} unknown={:08x} ls={:?} rs={:?} lt={} rt={}  {}",
                    raw.join(" "),
                    k.buttons,
                    k.unknown_bits(),
                    k.left,
                    k.right,
                    k.lt,
                    k.rt,
                    k.pressed().join(" ")
                );
                last = Some(k.raw);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if !answered {
        bail!("the controller did not answer the key-state request");
    }
    Ok(())
}

fn battery(dev: &mut Device) -> Result<()> {
    match dev.pad_status()? {
        Some(p) => {
            println!("{}%", p.battery);
            Ok(())
        }
        None => bail!(
            "no answer from a controller behind a 2.4G dongle (wired, switched off or not paired)"
        ),
    }
}

const WAYBAR_POLL: Duration = Duration::from_secs(5);
const WAYBAR_SEARCH: Duration = Duration::from_secs(3);

#[derive(Clone, Copy)]
enum Seen {
    Absent,
    Cable,
    Battery { level: u8, slot: Option<u16> },
}

fn look(dev: &mut Device) -> u2_core::Result<Seen> {
    if dev.pid == PID_DONGLE && dev.pad_connected()? == Some(false) {
        return Ok(Seen::Absent);
    }
    let slot = dev.current_slot()?;
    Ok(match dev.pad_status()? {
        Some(p) => Seen::Battery {
            level: p.battery,
            slot,
        },
        None if dev.pid == PID_WIRED => Seen::Cable,
        None => Seen::Absent,
    })
}

fn waybar_line(seen: &Seen, charging: bool) -> Value {
    let profile = |slot: Option<u16>| match slot {
        Some(s @ 0..=2) => format!("\nProfile {}", s + 1),
        Some(3) => "\nDefault profile".to_string(),
        _ => String::new(),
    };
    match *seen {
        Seen::Absent => json!({"text": "", "tooltip": "", "class": "absent"}),
        Seen::Cable => json!({
            "text": "USB",
            "alt": "usb",
            "class": ["usb", "charging"],
            "tooltip": "8BitDo Ultimate 2 · USB cable\nCharging (battery level is not reported over the cable)",
        }),
        Seen::Battery { level, slot } => {
            let mut class = Vec::new();
            if charging {
                class.push("charging");
            }
            if level <= 15 {
                class.push("critical");
            } else if level <= 30 {
                class.push("warning");
            }
            let state = if charging { ", charging" } else { "" };
            json!({
                "text": format!("{level}%"),
                "alt": if charging { "charging" } else { "battery" },
                "percentage": level,
                "class": class,
                "tooltip": format!("8BitDo Ultimate 2 · 2.4G dongle\nBattery {level}%{state}{}", profile(slot)),
            })
        }
    }
}

fn waybar(path: Option<&Path>) -> Result<()> {
    let mut out = io::stdout().lock();
    let mut dev: Option<Device> = None;
    let mut charge = Charge::default();
    let mut last = String::new();
    let mut shown: Option<(u8, Option<u16>)> = None;
    let mut missed = false;
    loop {
        if dev.is_none() {
            dev = Device::open(path).ok();
        }
        let mut seen = match dev.as_mut().map(look) {
            Some(Ok(seen)) => seen,
            Some(Err(_)) => {
                dev = None;
                Seen::Absent
            }
            None => Seen::Absent,
        };
        match seen {
            Seen::Battery { level, slot } => {
                shown = Some((level, slot));
                missed = false;
            }
            _ if dev.is_some() && !missed && shown.is_some() => {
                missed = true;
                if let Some((level, slot)) = shown {
                    seen = Seen::Battery { level, slot };
                }
            }
            _ => {
                shown = None;
                missed = false;
            }
        }
        let now = Instant::now();
        match &seen {
            Seen::Battery { level, .. } => charge.observe(Some(*level), now),
            _ => charge = Charge::default(),
        }
        let line = waybar_line(&seen, charge.charging(now)).to_string();
        if line != last {
            if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                return Ok(());
            }
            last = line;
        }
        thread::sleep(if dev.is_some() {
            WAYBAR_POLL
        } else {
            WAYBAR_SEARCH
        });
    }
}

fn dump(dev: &mut Device, output: Option<&Path>) -> Result<()> {
    let text = serde_json::to_string_pretty(&record::decode(&dev.read_config()?)?)?;
    match output {
        Some(path) => {
            fs::write(path, text + "\n").with_context(|| format!("writing {}", path.display()))?
        }
        None => println!("{text}"),
    }
    Ok(())
}

fn apply(
    dev: &mut Device,
    build: impl FnOnce(&[u8]) -> Result<Value>,
    dry_run: bool,
) -> Result<()> {
    let cur = dev.read_config()?;
    let doc = build(&cur)?;
    let (new, changed) = record::encode(&doc, &cur)?;
    println!("changed:");
    if changed.is_empty() {
        println!("  (nothing)");
    }
    for line in &changed {
        println!("  {line}");
    }
    let Some(span) = record::changed_span(&cur, &new) else {
        return Ok(());
    };
    if dry_run {
        println!(
            "dry run: bytes {}..{} would be written",
            span.start, span.end
        );
        return Ok(());
    }
    dev.write_config(&new, Some(span.clone()))?;
    if !record::same(&new, &dev.read_config()?, Some(span)) {
        bail!("verify failed: the controller's config differs from what was written");
    }
    println!("saved and verified");
    Ok(())
}

fn theme(dev: &mut Device, name: Option<&str>) -> Result<()> {
    if let Some(name) = name {
        dev.set_theme(Theme::from_name(name).context("unknown theme")?)?;
    }
    match dev.theme()? {
        Some(code) => match Theme::from_code(code) {
            Some(t) => println!("{}", t.name()),
            None => println!("unknown ({code})"),
        },
        None => bail!("no answer from controller"),
    }
    Ok(())
}

fn backup(dev: &mut Device, file: &Path) -> Result<()> {
    let data = dev.read_config()?;
    fs::write(file, &data).with_context(|| format!("writing {}", file.display()))?;
    println!("saved {} bytes to {}", data.len(), file.display());
    Ok(())
}

fn restore(dev: &mut Device, file: &Path) -> Result<()> {
    let data = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    if data.len() != CFG_SIZE {
        bail!(
            "{}: expected {CFG_SIZE} bytes, got {}",
            file.display(),
            data.len()
        );
    }
    dev.write_config(&data, None)?;
    if !record::same(&data, &dev.read_config()?, None) {
        bail!("verify failed: the controller's config differs from the backup");
    }
    println!("restored");
    Ok(())
}

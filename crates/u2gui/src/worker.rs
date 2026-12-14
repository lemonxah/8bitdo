use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use u2_core::protocol::{Info, PID_DONGLE, PadStatus, Theme};
use u2_core::{Device, Error, record};

use crate::backups;
use crate::input::{Input, State};

const RETRY: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_secs(5);
const LIVE: Duration = Duration::from_millis(33);
const RUMBLE_FOR: u16 = 1000;
const RUMBLE_REFRESH: Duration = Duration::from_millis(500);
const QUIET: [u8; 2] = [0, 0];

pub enum Job {
    Reload,
    Write { base: Vec<u8>, new: Vec<u8> },
    Apply { base: Vec<u8>, new: Vec<u8> },
    Restore(Vec<u8>),
    SetTheme(Theme),
    BackupNow,
    Rumble([u8; 2]),
}

#[derive(Clone, Debug)]
pub struct Status {
    pub path: PathBuf,
    pub pid: u16,
    pub info: Info,
    pub pad: Option<PadStatus>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Link {
    Searching(String),
    NoController,
    Ready(Status),
}

pub enum Event {
    Link(Link),
    Loaded(Vec<u8>),
    Applied(Vec<u8>),
    Slot(Option<u16>),
    Theme(Option<u8>),
    Battery(Option<PadStatus>),
    Busy(bool),
    Done(String),
    Failed(String),
}

pub struct Worker {
    jobs: Sender<Job>,
    events: Receiver<Event>,
}

impl Worker {
    pub fn spawn(ctx: Context, input: Input) -> Self {
        let (jobs, job_rx) = channel();
        let (out, events) = channel();
        thread::Builder::new()
            .name("u2-device".into())
            .spawn(move || {
                Session {
                    dev: None,
                    ready: false,
                    out,
                    ctx,
                    input,
                    polled: Instant::now(),
                    rumbling: QUIET,
                    rumbled: Instant::now(),
                    backed_up: false,
                }
                .run(&job_rx)
            })
            .expect("cannot start the device thread");
        Worker { jobs, events }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

enum Fail {
    Device(Error),
    Other(String),
}

impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail::Device(e)
    }
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        Fail::Other(format!("Cannot save the backup, nothing was written: {e}"))
    }
}

struct Session {
    dev: Option<Device>,
    ready: bool,
    out: Sender<Event>,
    ctx: Context,
    input: Input,
    polled: Instant,
    rumbling: [u8; 2],
    rumbled: Instant,
    backed_up: bool,
}

impl Session {
    fn emit(&self, event: Event) {
        let _ = self.out.send(event);
        self.ctx.request_repaint();
    }

    fn lose(&mut self, why: String) {
        self.dev = None;
        self.ready = false;
        self.rumbling = QUIET;
        self.input.set(State::default());
        self.emit(Event::Link(Link::Searching(why)));
    }

    fn run(mut self, jobs: &Receiver<Job>) {
        loop {
            if !self.ready {
                self.connect();
            }
            let wait = if self.ready { LIVE } else { RETRY };
            match jobs.recv_timeout(wait) {
                Ok(Job::Rumble(levels)) if self.ready => {
                    if let Some(dev) = self.dev.as_mut()
                        && let Err(e) = dev.rumble(levels[0], levels[1], RUMBLE_FOR)
                    {
                        self.emit(Event::Failed(e.to_string()));
                    }
                }
                Ok(job) if self.ready => {
                    self.emit(Event::Busy(true));
                    let result = self.handle(job);
                    self.emit(Event::Busy(false));
                    match result {
                        Ok(message) => self.emit(Event::Done(message)),
                        Err(Fail::Other(message)) => self.emit(Event::Failed(message)),
                        Err(Fail::Device(e)) => {
                            if matches!(e, Error::Io(_)) {
                                self.lose("connection lost".into());
                            }
                            self.emit(Event::Failed(e.to_string()));
                        }
                    }
                }
                Ok(_) => self.emit(Event::Failed("The controller is not connected.".into())),
                Err(RecvTimeoutError::Timeout) if self.ready => {
                    if let Err(e) = self.tick() {
                        self.lose(e.to_string());
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn connect(&mut self) {
        if let Err(e) = self.try_connect() {
            self.lose(e.to_string());
        }
    }

    fn try_connect(&mut self) -> u2_core::Result<()> {
        let dev = match &mut self.dev {
            Some(dev) => dev,
            None => self.dev.insert(Device::open(None)?),
        };
        if dev.pid == PID_DONGLE && dev.pad_connected()? == Some(false) {
            self.emit(Event::Link(Link::NoController));
            return Ok(());
        }
        let info = dev.info()?.ok_or(Error::NoAnswer)?;
        let pad = dev.pad_status()?;
        let theme = dev.theme()?;
        let cfg = dev.read_config()?;
        let status = Status {
            path: dev.path.clone(),
            pid: dev.pid,
            info,
            pad,
            warning: dev.warning.clone(),
        };
        self.ready = true;
        self.emit(Event::Link(Link::Ready(status)));
        self.emit(Event::Theme(theme));
        self.emit(Event::Loaded(cfg));
        Ok(())
    }

    fn tick(&mut self) -> u2_core::Result<()> {
        if self.polled.elapsed() >= POLL {
            self.polled = Instant::now();
            self.poll()?;
        }
        if !self.ready || !self.input.wanted() {
            self.set_rumble(QUIET)?;
            if self.input.set(State::default()) {
                self.ctx.request_repaint();
            }
            return Ok(());
        }
        let Some(dev) = self.dev.as_mut() else {
            return Ok(());
        };
        let Some(keys) = dev.keys()? else {
            return Ok(());
        };
        let live = State::from_keys(&keys);
        let want = match self.input.rumble_levels() {
            Some([l, r]) => [
                if live.down("LT") || keys.lt > 0 { l } else { 0 },
                if live.down("RT") || keys.rt > 0 { r } else { 0 },
            ],
            None => QUIET,
        };
        if self.input.set(live) {
            self.ctx.request_repaint();
        }
        self.set_rumble(want)
    }

    fn set_rumble(&mut self, want: [u8; 2]) -> u2_core::Result<()> {
        let refresh = want != QUIET && self.rumbled.elapsed() >= RUMBLE_REFRESH;
        if want == self.rumbling && !refresh {
            return Ok(());
        }
        let Some(dev) = self.dev.as_mut() else {
            return Ok(());
        };
        dev.rumble(want[0], want[1], RUMBLE_FOR)?;
        self.rumbling = want;
        self.rumbled = Instant::now();
        Ok(())
    }

    fn poll(&mut self) -> u2_core::Result<()> {
        let Some(dev) = self.dev.as_mut() else {
            return Ok(());
        };
        if dev.pid == PID_DONGLE && dev.pad_connected()? == Some(false) {
            self.ready = false;
            self.input.set(State::default());
            self.emit(Event::Link(Link::NoController));
            return Ok(());
        }
        let pad = dev.pad_status()?;
        let slot = dev.current_slot()?;
        self.emit(Event::Battery(pad));
        self.emit(Event::Slot(slot));
        Ok(())
    }

    fn handle(&mut self, job: Job) -> Result<String, Fail> {
        let Some(dev) = self.dev.as_mut() else {
            return Err(Fail::Device(Error::NotFound));
        };
        match job {
            Job::Reload => {
                let cfg = dev.read_config()?;
                self.emit(Event::Loaded(cfg));
                Ok("Reloaded the config from the controller.".into())
            }
            Job::Write { base, new } => {
                let fresh = dev.read_config()?;
                if fresh != base {
                    self.emit(Event::Loaded(fresh));
                    return Err(Fail::Other(
                        "The config on the controller changed since it was loaded, so it was reloaded. Nothing was written."
                            .into(),
                    ));
                }
                let Some(span) = record::changed_span(&base, &new) else {
                    return Ok("Nothing to save.".into());
                };
                let saved = backups::save(&fresh)?;
                dev.write_config(&new, Some(span.clone()))?;
                let check = dev.read_config()?;
                let ok = record::same(&new, &check, Some(span));
                self.emit(Event::Loaded(check));
                if ok {
                    Ok(format!(
                        "Saved and verified. The previous config is backed up as {}.",
                        file_name(&saved)
                    ))
                } else {
                    Err(Fail::Other(format!(
                        "Verify failed: the controller's config differs from what was written. The previous config is backed up as {}.",
                        file_name(&saved)
                    )))
                }
            }
            Job::Apply { base, new } => {
                let fresh = dev.read_config()?;
                if fresh != base {
                    self.emit(Event::Loaded(fresh));
                    return Err(Fail::Other(
                        "The config on the controller changed since it was loaded, so it was reloaded. Nothing was written.".into(),
                    ));
                }
                let Some(span) = record::changed_span(&base, &new) else {
                    return Ok(String::new());
                };
                if !self.backed_up {
                    backups::save(&fresh)?;
                    self.backed_up = true;
                }
                dev.write_config(&new, Some(span.clone()))?;
                let check = dev.read_config()?;
                let ok = record::same(&new, &check, Some(span));
                self.emit(Event::Applied(check));
                if ok {
                    Ok("Lights updated on the controller.".into())
                } else {
                    Err(Fail::Other("Verify failed: the lights written differ from what the controller read back.".into()))
                }
            }
            Job::Restore(data) => {
                let fresh = dev.read_config()?;
                let saved = backups::save(&fresh)?;
                dev.write_config(&data, None)?;
                let check = dev.read_config()?;
                let ok = record::same(&data, &check, None);
                self.emit(Event::Loaded(check));
                if ok {
                    Ok(format!(
                        "Backup restored and verified. The config it replaced is backed up as {}.",
                        file_name(&saved)
                    ))
                } else {
                    Err(Fail::Other(
                        "Verify failed: the controller's config differs from the backup.".into(),
                    ))
                }
            }
            Job::SetTheme(theme) => {
                dev.set_theme(theme)?;
                let now = dev.theme()?;
                self.emit(Event::Theme(now));
                Ok(format!("Light mode set to {}.", theme_label(theme)))
            }
            Job::Rumble(_) => Ok(String::new()),
            Job::BackupNow => {
                let cfg = dev.read_config()?;
                let saved = backups::save(&cfg)?;
                Ok(format!("Backed up as {}.", file_name(&saved)))
            }
        }
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

pub fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::Dynamic => "Dynamic",
        Theme::Hotwheel => "Hot wheel",
        Theme::Custom => "Custom",
        Theme::Off => "Off",
    }
}

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, ComboBox, FontId, Frame, Grid, Id, Layout,
    Margin, Modal, Panel, Rect, RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, pos2,
    vec2,
};
use serde_json::Value;
use u2_core::protocol::{CFG_SIZE, KEY_BITS, PID_DONGLE, PID_WIRED, Theme};
use u2_core::record;

use crate::backups::{self, Backup};
use crate::controller::{self, Pad, Rings, Side};
use crate::icons::{self, Icon};
use crate::input::{Input, State};
use crate::theme::{
    self, ACCENT, BAD, BG, DIM, FOOT, GOOD, MUTED, RAISED, TEXT, TRACK, WARN, WHITE,
};
use crate::widgets::{
    button_label, byte_drag, card, color, doc_level, doc_range, feature_toggle, get, heading, hint,
    key_label, name_edit, rgb, row, segmented, set, set_rgb, short_key, swatch, text,
};
use crate::worker::{Event, Job, Link, Status, Worker, theme_label};
use u2_core::charge::Charge;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Mapping,
    Macros,
    Sticks,
    Triggers,
    Vibration,
    Lights,
    Motion,
}

impl Tab {
    const ALL: [Tab; 7] = [
        Tab::Mapping,
        Tab::Macros,
        Tab::Sticks,
        Tab::Triggers,
        Tab::Vibration,
        Tab::Lights,
        Tab::Motion,
    ];

    fn name(self) -> &'static str {
        match self {
            Tab::Mapping => "Mapping",
            Tab::Macros => "Macros",
            Tab::Sticks => "Stick",
            Tab::Triggers => "Trigger",
            Tab::Vibration => "Vibration",
            Tab::Lights => "LED",
            Tab::Motion => "Motion",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Tab::Mapping => Icon::Mapping,
            Tab::Macros => Icon::Macro,
            Tab::Sticks => Icon::Stick,
            Tab::Triggers => Icon::Trigger,
            Tab::Vibration => Icon::Vibration,
            Tab::Lights => Icon::Light,
            Tab::Motion => Icon::Motion,
        }
    }
}

const GROUPS: [(&str, &[&str]); 5] = [
    (
        "Buttons",
        &[
            "A",
            "B",
            "X",
            "Y",
            "LB",
            "RB",
            "LT",
            "RT",
            "L3",
            "R3",
            "Select",
            "Start",
            "Home",
            "Menu",
            "Screenshot",
        ],
    ),
    ("D-pad", &["Up", "Down", "Left", "Right"]),
    ("Left stick", &["LS_Up", "LS_Down", "LS_Left", "LS_Right"]),
    ("Right stick", &["RS_Up", "RS_Down", "RS_Left", "RS_Right"]),
    (
        "Extra",
        &[
            "P1",
            "P2",
            "P3",
            "P4",
            "P5",
            "TurboSingle",
            "TurboAuto",
            "None",
        ],
    ),
];

const PRESETS: [Color32; 7] = [
    Color32::from_rgb(0xFF, 0x00, 0x00),
    Color32::from_rgb(0x8B, 0x00, 0xFF),
    Color32::from_rgb(0x00, 0x00, 0xFF),
    Color32::from_rgb(0x00, 0x7F, 0xFF),
    Color32::from_rgb(0x00, 0xFF, 0x00),
    Color32::from_rgb(0xFF, 0xFF, 0x00),
    Color32::from_rgb(0xFF, 0xA5, 0x00),
];

enum Confirm {
    Restore(PathBuf, String),
    Reset(usize),
}

type Pending = Option<Result<(Vec<u8>, Vec<String>), String>>;

pub struct App {
    worker: Worker,
    input: Input,
    live: State,
    link: Link,
    base: Option<Vec<u8>>,
    doc: Option<Value>,
    theme: Option<u8>,
    slot: usize,
    tab: Tab,
    busy: bool,
    message: Option<(bool, String)>,
    backups: Option<Vec<Backup>>,
    confirm: Option<Confirm>,
    renaming: bool,
    side: Side,
    button: &'static str,
    stick: usize,
    led: usize,
    led_mode: Theme,
    active: Option<u16>,
    charge: Charge,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let input = Input::default();
        App {
            worker: Worker::spawn(cc.egui_ctx.clone(), input.clone()),
            input,
            live: State::default(),
            link: Link::Searching("starting".into()),
            base: None,
            doc: None,
            theme: None,
            slot: 0,
            tab: Tab::Mapping,
            busy: false,
            message: None,
            backups: None,
            confirm: None,
            renaming: false,
            side: Side::Front,
            button: "A",
            stick: 0,
            led: 0,
            led_mode: Theme::Dynamic,
            active: None,
            charge: Charge::default(),
        }
    }

    fn ready(&self) -> bool {
        matches!(self.link, Link::Ready(_)) && !self.busy
    }

    fn pending(&self) -> Pending {
        let (doc, base) = (self.doc.as_ref()?, self.base.as_ref()?);
        Some(record::encode(doc, base).map_err(|e| e.to_string()))
    }

    fn has_edits(&self) -> bool {
        match self.pending() {
            Some(Ok((_, changed))) => !changed.is_empty(),
            Some(Err(_)) => true,
            None => false,
        }
    }

    fn send(&mut self, job: Job) {
        self.busy = true;
        self.message = None;
        self.worker.send(job);
    }

    fn drain_events(&mut self) {
        for event in self.worker.events() {
            match event {
                Event::Link(link) => {
                    match &link {
                        Link::Ready(status) => self
                            .charge
                            .observe(status.pad.map(|p| p.battery), Instant::now()),
                        _ => self.charge = Charge::default(),
                    }
                    self.link = link;
                }
                Event::Loaded(cfg) => self.loaded(cfg),
                Event::Applied(cfg) => {
                    self.active = record::cur_slot(&cfg).or(self.active);
                    self.base = Some(cfg);
                }
                Event::Slot(slot) => self.active = slot.or(self.active),
                Event::Theme(theme) => {
                    self.theme = theme;
                    if let Some(t) = theme.and_then(Theme::from_code) {
                        self.led_mode = t;
                    }
                }
                Event::Battery(pad) => {
                    self.charge.observe(pad.map(|p| p.battery), Instant::now());
                    if let Link::Ready(status) = &mut self.link {
                        status.pad = pad;
                    }
                }
                Event::Busy(busy) => self.busy = busy,
                Event::Done(message) if message.is_empty() => {}
                Event::Done(message) => self.message = Some((false, message)),
                Event::Failed(message) => self.message = Some((true, message)),
            }
        }
    }

    fn loaded(&mut self, cfg: Vec<u8>) {
        if self.base.as_ref() == Some(&cfg) {
            return;
        }
        let kept = self
            .doc
            .as_ref()
            .is_some_and(|doc| record::encode(doc, &cfg).is_ok_and(|(_, c)| c.is_empty()));
        let dropped = !kept && self.has_edits();
        self.active = record::cur_slot(&cfg).or(self.active);
        match record::decode(&cfg) {
            Ok(doc) => {
                if self.base.is_none()
                    && let Some(active) = get(&doc, "/cur_slot").as_u64().filter(|s| *s < 3)
                {
                    self.slot = active as usize;
                }
                self.doc = Some(doc);
                self.base = Some(cfg);
                if dropped {
                    self.message =
                        Some((true, "The controller's config changed, so it was reloaded and unsaved edits were dropped.".into()));
                }
            }
            Err(e) => self.message = Some((true, e.to_string())),
        }
    }

    fn profile_label(&self, n: usize) -> String {
        let mut label = format!("Profile {}", n + 1);
        let Some(d) = &self.doc else { return label };
        let name = text(d, &format!("/slots/{n}/name"));
        if text(d, &format!("/slots/{n}/flag")) != "enabled" {
            label.push_str(" · empty");
        } else if !name.is_empty() {
            label.push_str(&format!(" · {name}"));
        }
        if get(d, "/cur_slot").as_u64() == Some(n as u64) {
            label.push_str("  ●");
        }
        label
    }

    fn slot_used(&self) -> bool {
        self.doc
            .as_ref()
            .is_some_and(|d| text(d, &format!("/slots/{}/flag", self.slot)) == "enabled")
    }

    fn header(&mut self, ui: &mut Ui, pending: &Pending) {
        let ready = self.ready();
        let used = self.slot_used();
        let changes = match pending {
            Some(Ok((_, c))) => c.len(),
            _ => 0,
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Profile").size(13.0).color(MUTED));
                ui.horizontal(|ui| {
                    let labels: Vec<String> = (0..3).map(|n| self.profile_label(n)).collect();
                    ComboBox::from_id_salt("profile")
                        .width(300.0)
                        .selected_text(RichText::new(&labels[self.slot]).size(20.0).color(WHITE))
                        .show_ui(ui, |ui| {
                            for (n, label) in labels.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.slot,
                                    n,
                                    RichText::new(label).size(16.0),
                                );
                            }
                        });
                    if ui
                        .add_enabled(used, Button::new("Rename").corner_radius(15))
                        .clicked()
                    {
                        self.renaming = true;
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (label, fill, ink) = if changes > 0 {
                    (format!("Sync  ·  {changes}"), ACCENT, BG)
                } else {
                    ("Synced".to_string(), RAISED, DIM)
                };
                let sync = Button::new(RichText::new(label).size(16.0).strong().color(ink))
                    .fill(fill)
                    .corner_radius(20)
                    .min_size(vec2(130.0, 40.0));
                if ui
                    .add_enabled(ready && changes > 0, sync)
                    .on_hover_text("Write the changed settings to the controller")
                    .clicked()
                    && let (Some(Ok((new, _))), Some(base)) = (pending, self.base.clone())
                {
                    self.send(Job::Write {
                        base,
                        new: new.clone(),
                    });
                }
                if ui
                    .add_enabled(
                        used,
                        Button::new("Reset")
                            .corner_radius(20)
                            .min_size(vec2(84.0, 40.0)),
                    )
                    .on_hover_text("Reset this profile to the official app's defaults")
                    .clicked()
                {
                    self.confirm = Some(Confirm::Reset(self.slot));
                }
                if ui
                    .add(
                        Button::new("Backups")
                            .corner_radius(20)
                            .min_size(vec2(96.0, 40.0)),
                    )
                    .clicked()
                {
                    self.backups = Some(backups::list());
                }
                if ui
                    .add_enabled(
                        ready,
                        Button::new("Reload")
                            .corner_radius(20)
                            .min_size(vec2(84.0, 40.0)),
                    )
                    .on_hover_text("Read the config from the controller again")
                    .clicked()
                {
                    self.send(Job::Reload);
                }
                ui.add_space(18.0);
                self.status_block(ui);
            });
        });
    }

    fn status_block(&self, ui: &mut Ui) {
        let (dot, title, detail) = match &self.link {
            Link::Searching(why) => (
                DIM,
                "No Device Connected".to_string(),
                why.chars().take(60).collect::<String>(),
            ),
            Link::NoController => (
                WARN,
                "Controller not linked".to_string(),
                "Switch it on or lift it off the dock".to_string(),
            ),
            Link::Ready(status) => (
                GOOD,
                connection(status),
                details(
                    status,
                    self.doc.as_ref(),
                    self.charge.charging(Instant::now()),
                ),
            ),
        };
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("●").color(dot));
                let shown = ui.label(RichText::new(title).color(WHITE));
                if let Link::Ready(status) = &self.link {
                    shown.on_hover_text(status.path.display().to_string());
                }
            });
            ui.label(RichText::new(detail).size(12.5).color(MUTED));
            if let Link::Ready(Status {
                warning: Some(w), ..
            }) = &self.link
            {
                ui.label(RichText::new(w).size(12.5).color(WARN));
            }
        });
    }

    fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for tab in Tab::ALL {
                let (rect, resp) = ui.allocate_exact_size(vec2(104.0, 82.0), Sense::click());
                let sel = self.tab == tab;
                let color = if sel {
                    ACCENT
                } else if resp.hovered() {
                    WHITE
                } else {
                    DIM
                };
                let p = ui.painter();
                icons::draw(
                    p,
                    tab.icon(),
                    Rect::from_center_size(rect.center_top() + vec2(0.0, 28.0), Vec2::splat(34.0)),
                    color,
                );
                p.text(
                    rect.center_top() + vec2(0.0, 62.0),
                    Align2::CENTER_CENTER,
                    tab.name(),
                    FontId::proportional(14.0),
                    color,
                );
                if sel {
                    p.rect_filled(
                        Rect::from_center_size(
                            rect.center_bottom() - vec2(0.0, 2.0),
                            vec2(40.0, 3.0),
                        ),
                        1.5,
                        ACCENT,
                    );
                }
                if resp.clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.separator();
    }

    fn footer(&mut self, ui: &mut Ui, pending: &Pending) {
        ui.horizontal(|ui| {
            if self.busy {
                ui.spinner();
                ui.label("Talking to the controller…");
            } else if let Some((error, message)) = &self.message {
                ui.colored_label(if *error { BAD } else { GOOD }, message);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match pending {
                Some(Ok((_, changed))) if !changed.is_empty() => {
                    if ui.add_enabled(!self.busy, Button::new("Discard")).clicked() {
                        self.doc = self.base.as_deref().and_then(|b| record::decode(b).ok());
                    }
                    let plural = if changed.len() == 1 { "" } else { "s" };
                    ui.label(
                        RichText::new(format!("{} unsaved change{plural}", changed.len()))
                            .color(WARN),
                    )
                    .on_hover_ui(|ui| {
                        for path in changed.iter().take(40) {
                            ui.monospace(path);
                        }
                        if changed.len() > 40 {
                            ui.label(format!("… and {} more", changed.len() - 40));
                        }
                    });
                }
                Some(Err(e)) => {
                    ui.colored_label(BAD, e);
                }
                _ => {
                    ui.label(RichText::new("All changes synced").color(MUTED));
                }
            });
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        let ready = self.ready();
        self.input.test_rumble(None);
        let waiting = matches!(self.link, Link::NoController);
        let Some(doc) = self.doc.as_mut() else {
            idle_view(ui, waiting, &self.live);
            return;
        };
        let n = self.slot;
        let s = format!("/slots/{n}");
        if text(doc, &format!("{s}/flag")) != "enabled" {
            match empty_view(ui, n, &self.live) {
                EmptyAction::Create => {
                    let _ = record::default_slot(doc, n, &format!("Profile {}", n + 1));
                }
                EmptyAction::Backups => self.backups = Some(backups::list()),
                EmptyAction::None => {}
            }
            return;
        }
        let mode = get(doc, "/gamepad_mode").as_u64().unwrap_or(3);
        let strength = |side: &str| {
            (get(doc, &format!("{s}/rumble/{side}"))
                .as_f64()
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
                * 255.0)
                .round() as u8
        };
        self.input.test_rumble(
            (self.tab == Tab::Vibration).then(|| [strength("left"), strength("right")]),
        );
        match self.tab {
            Tab::Mapping => mapping_view(
                ui,
                doc,
                &s,
                mode,
                &mut self.side,
                &mut self.button,
                &self.live,
            ),
            Tab::Macros => macros_view(ui, doc, &s),
            Tab::Sticks => sticks_view(ui, doc, &s, &mut self.stick, &self.live),
            Tab::Triggers => triggers_view(ui, doc, &s, &self.live),
            Tab::Vibration => {
                if let Some(levels) = vibration_view(ui, doc, &s, &self.live, ready) {
                    self.worker.send(Job::Rumble(levels));
                }
            }
            Tab::Lights => {
                if self.active != Some(n as u16) {
                    let now = match self.active {
                        Some(a) if a < 3 => format!("Profile {}", a + 1),
                        _ => "its default profile".to_string(),
                    };
                    ui.label(
                        RichText::new(format!(
                            "The controller is using {now}, so it shows those lights. Press the profile button (the small pill below Home) until Profile {} is active to see these.",
                            n + 1
                        ))
                        .color(WARN),
                    );
                    ui.add_space(6.0);
                }
                if let Some(t) = lights_view(
                    ui,
                    doc,
                    &s,
                    &mut self.led_mode,
                    &mut self.led,
                    ready,
                    &self.live,
                ) {
                    self.busy = true;
                    self.message = None;
                    self.worker.send(Job::SetTheme(t));
                }
            }
            Tab::Motion => motion_view(ui, doc, &s),
        }
    }

    fn apply_lights(&mut self, ui: &Ui) {
        if self.tab != Tab::Lights || !self.ready() || ui.input(|i| i.pointer.any_down()) {
            return;
        }
        let (Some(doc), Some(base)) = (&self.doc, &self.base) else {
            return;
        };
        let live = record::decode(base)
            .is_ok_and(|b| text(&b, &format!("/slots/{}/flag", self.slot)) == "enabled");
        if !live {
            return;
        }
        let prefix = format!("slots/{}/led_", self.slot);
        if let Ok((new, changed)) = record::encode_where(doc, base, |p| p.starts_with(&prefix))
            && !changed.is_empty()
        {
            let base = base.clone();
            self.send(Job::Apply { base, new });
        }
    }

    fn dialogs(&mut self, ui: &mut Ui) {
        let ready = self.ready();
        if self.renaming {
            let slot = self.slot;
            let mut done = false;
            let response = Modal::new(Id::unique("rename")).show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                heading(ui, "Profile name");
                hint(ui, "Up to 16 characters. Saved when you press Sync.");
                ui.add_space(6.0);
                if let Some(doc) = self.doc.as_mut() {
                    name_edit(ui, doc, &format!("/slots/{slot}/name"));
                }
                ui.add_space(10.0);
                done = ui.button("Done").clicked();
            });
            if done || response.should_close() {
                self.renaming = false;
            }
        }

        if let Some(list) = &self.backups {
            let (mut close, mut now, mut restore) = (false, false, None);
            let response = Modal::new(Id::unique("backups")).show(ui.ctx(), |ui| {
                ui.set_width(480.0);
                heading(ui, "Backups");
                hint(ui, "The whole config is saved here before every write.");
                ui.label(
                    RichText::new(backups::dir().display().to_string())
                        .size(12.0)
                        .color(MUTED),
                );
                ui.add_space(8.0);
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    if list.is_empty() {
                        ui.label("No backups yet.");
                    }
                    Grid::new("backup-list")
                        .striped(true)
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            for b in list {
                                ui.label(&b.label);
                                if ui.add_enabled(ready, Button::new("Restore…")).clicked() {
                                    restore = Some((b.path.clone(), b.label.clone()));
                                }
                                ui.end_row();
                            }
                        });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(ready, Button::new("Back up now")).clicked() {
                        now = true;
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
            if response.should_close() || close || now || restore.is_some() {
                self.backups = None;
            }
            if now {
                self.send(Job::BackupNow);
            }
            if let Some((path, label)) = restore {
                self.confirm = Some(Confirm::Restore(path, label));
            }
        }

        let Some(confirm) = &self.confirm else { return };
        let (title, body, action) = match confirm {
            Confirm::Restore(_, label) => (
                "Restore backup?".to_string(),
                format!(
                    "This writes the backup from {label} to the controller and replaces all three profiles. The current config is backed up first."
                ),
                "Restore",
            ),
            Confirm::Reset(n) => (
                format!("Reset profile {}?", n + 1),
                "Every setting in this profile goes back to the official app's defaults. The name is kept. Nothing is written until you press Sync."
                    .to_string(),
                "Reset",
            ),
        };
        let allowed = ready || matches!(confirm, Confirm::Reset(_));
        let mut choice = None;
        let response = Modal::new(Id::unique("confirm")).show(ui.ctx(), |ui| {
            ui.set_width(420.0);
            heading(ui, &title);
            ui.add_space(6.0);
            ui.label(body);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(allowed, Button::new(action)).clicked() {
                    choice = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(false);
                }
            });
        });
        if response.should_close() && choice.is_none() {
            choice = Some(false);
        }
        let Some(yes) = choice else { return };
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        if !yes {
            return;
        }
        match confirm {
            Confirm::Restore(path, _) => match fs::read(&path) {
                Ok(data) if data.len() == CFG_SIZE => self.send(Job::Restore(data)),
                Ok(data) => {
                    self.message = Some((
                        true,
                        format!(
                            "{} is {} bytes, expected {CFG_SIZE}.",
                            path.display(),
                            data.len()
                        ),
                    ))
                }
                Err(e) => {
                    self.message = Some((true, format!("Cannot read {}: {e}", path.display())))
                }
            },
            Confirm::Reset(n) => {
                if let Some(doc) = self.doc.as_mut() {
                    let name = text(doc, &format!("/slots/{n}/name"));
                    let _ = record::default_slot(doc, n, &name);
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.input.want(ui.ctx().input(|i| i.focused));
        self.live = self.input.state();
        let pending = self.pending();
        Panel::top("header")
            .frame(Frame::new().fill(BG).inner_margin(Margin {
                left: 28,
                right: 28,
                top: 18,
                bottom: 4,
            }))
            .show(ui, |ui| self.header(ui, &pending));
        Panel::top("tabs")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 0)))
            .show(ui, |ui| self.tabs(ui));
        Panel::bottom("footer")
            .frame(
                Frame::new()
                    .fill(FOOT)
                    .inner_margin(Margin::symmetric(28, 8)),
            )
            .show(ui, |ui| self.footer(ui, &pending));
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(28)))
            .show(ui, |ui| self.content(ui));
        self.apply_lights(ui);
        self.dialogs(ui);
    }
}

fn connection(status: &Status) -> String {
    let via = match status.pid {
        PID_DONGLE => "2.4G dongle",
        PID_WIRED if status.pad.is_some() => "2.4G dongle",
        PID_WIRED => "USB cable",
        _ => "connected",
    };
    format!("Ultimate 2 · {via}")
}

fn details(status: &Status, doc: Option<&Value>, charging: bool) -> String {
    let mut parts = Vec::new();
    match status.pad {
        Some(pad) if charging => parts.push(format!("Battery {}%, charging", pad.battery)),
        Some(pad) => parts.push(format!("Battery {}%", pad.battery)),
        None if status.pid == PID_WIRED => parts.push("Charging over USB".into()),
        None => {}
    }
    let firmware = status.pad.map_or(status.info.firmware, |p| p.firmware);
    parts.push(format!("Firmware {:.2}", f64::from(firmware) / 100.0));
    match doc.and_then(|d| get(d, "/gamepad_mode").as_u64()) {
        Some(0) => parts.push("Switch".into()),
        Some(1) => parts.push("Android".into()),
        Some(3) => parts.push("XInput".into()),
        _ => {}
    }
    parts.join(" · ")
}

fn split(ui: &mut Ui, panel_w: f32, panel_left: bool) -> (Rect, Rect, Rect) {
    let full = ui.available_rect_before_wrap();
    let gap = 28.0;
    if panel_left {
        let panel = Rect::from_min_max(full.min, pos2(full.left() + panel_w, full.bottom()));
        let draw = Rect::from_min_max(pos2(panel.right() + gap, full.top()), full.max);
        (full, draw, panel)
    } else {
        let panel = Rect::from_min_max(pos2(full.right() - panel_w, full.top()), full.max);
        let draw = Rect::from_min_max(full.min, pos2(panel.left() - gap, full.bottom()));
        (full, draw, panel)
    }
}

fn panel(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| card(ui, add));
    });
}

fn stage(ui: &mut Ui, title: &str, sub: &str, tiles: usize, live: &State) -> (Rect, Rect) {
    let area = ui.available_rect_before_wrap();
    let painter = ui.painter_at(area);
    painter.text(
        pos2(area.center().x, area.top() + 14.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(22.0),
        WHITE,
    );
    painter.text(
        pos2(area.center().x, area.top() + 42.0),
        Align2::CENTER_CENTER,
        sub,
        FontId::proportional(14.0),
        MUTED,
    );
    let bottom = if tiles > 0 { 150.0 } else { 20.0 };
    let pad = Pad::fit(
        Rect::from_min_max(
            pos2(area.left(), area.top() + 66.0),
            pos2(area.right(), area.bottom() - bottom),
        )
        .shrink(10.0),
    );
    controller::front(&painter, &pad, None, live.connected.then_some(live));
    let width = tiles as f32 * 120.0 + tiles.saturating_sub(1) as f32 * 16.0;
    let row = Rect::from_center_size(
        pos2(area.center().x, area.bottom() - 62.0),
        vec2(width, 110.0),
    );
    (area, row)
}

fn tile(ui: &mut Ui, icon: Icon, label: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(120.0, 110.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && resp.hovered();
    let p = ui.painter();
    p.rect_filled(rect, 6.0, if hot { RAISED } else { theme::CARD });
    if hot {
        p.rect_stroke(
            rect,
            6.0,
            Stroke::new(1.0, theme::ACCENT_DARK),
            egui::StrokeKind::Inside,
        );
    }
    let color = if !enabled {
        DIM.gamma_multiply(0.5)
    } else if hot {
        ACCENT
    } else {
        TEXT
    };
    icons::draw(
        p,
        icon,
        Rect::from_center_size(rect.center_top() + vec2(0.0, 42.0), Vec2::splat(30.0)),
        color,
    );
    p.text(
        rect.center_top() + vec2(0.0, 84.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        color,
    );
    enabled && resp.clicked()
}

fn idle_view(ui: &mut Ui, waiting: bool, live: &State) {
    let (title, sub) = if waiting {
        (
            "Waiting for the controller",
            "The 2.4G dongle is connected. Switch the controller on or lift it off the charging dock.",
        )
    } else {
        (
            "No Device Connected",
            "Plug in the controller or its 2.4G dongle.",
        )
    };
    let (area, _) = stage(ui, title, sub, 0, live);
    ui.allocate_rect(area, Sense::hover());
}

#[derive(PartialEq, Eq)]
enum EmptyAction {
    None,
    Create,
    Backups,
}

fn empty_view(ui: &mut Ui, n: usize, live: &State) -> EmptyAction {
    let (area, row) = stage(
        ui,
        &format!("Profile {} is empty", n + 1),
        "Create it with the official app's defaults, then customise it.",
        2,
        live,
    );
    let mut action = EmptyAction::None;
    ui.scope_builder(UiBuilder::new().max_rect(row), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            if tile(ui, Icon::Plus, "Create profile", true) {
                action = EmptyAction::Create;
            }
            if tile(ui, Icon::Folder, "Backups", true) {
                action = EmptyAction::Backups;
            }
        });
    });
    ui.allocate_rect(area, Sense::hover());
    action
}

fn mapping_view(
    ui: &mut Ui,
    doc: &mut Value,
    s: &str,
    mode: u64,
    side: &mut Side,
    button: &mut &'static str,
    live: &State,
) {
    let defaults = record::default_mapping(mode);
    let default_of = |b: &str| {
        defaults
            .iter()
            .find(|(x, _)| *x == b)
            .map_or("None", |(_, k)| *k)
    };
    let (full, area, side_panel) = split(ui, 400.0, false);

    let pad =
        Pad::fit(Rect::from_min_max(area.min, pos2(area.max.x, area.max.y - 56.0)).shrink(16.0));
    let painter = ui.painter_at(area);
    let spots = match side {
        Side::Front => {
            controller::front(&painter, &pad, None, Some(live));
            controller::front_spots(&pad)
        }
        Side::Back => {
            controller::back(&painter, &pad, Some(live));
            controller::back_spots(&pad)
        }
    };
    for spot in &spots {
        let target = text(doc, &format!("{s}/mapping/{}", spot.button));
        let resp = ui.interact(
            spot.rect,
            ui.scope_id()
                .with(("spot", spot.button, *side == Side::Front)),
            Sense::click(),
        );
        if resp.clicked() {
            *button = spot.button;
        }
        if *button == spot.button {
            controller::highlight(&painter, spot, ACCENT);
        } else if resp.hovered() {
            controller::highlight(&painter, spot, WHITE);
        }
        if target != default_of(spot.button) {
            controller::badge(&painter, spot, &short_key(&target));
        }
        resp.on_hover_text(format!(
            "{}  →  {}",
            button_label(spot.button),
            key_label(&target)
        ));
    }
    let seg = Rect::from_center_size(
        pos2(area.center().x, area.bottom() - 22.0),
        vec2(206.0, 40.0),
    );
    ui.scope_builder(UiBuilder::new().max_rect(seg), |ui| {
        segmented(ui, side, &[(Side::Front, "Front"), (Side::Back, "Back")])
    });

    panel(ui, side_panel, |ui| {
        let b = *button;
        let path = format!("{s}/mapping/{b}");
        let cur = text(doc, &path);
        ui.label(RichText::new(button_label(b)).size(22.0).color(WHITE));
        hint(ui, &format!("Sends: {}", key_label(&cur)));
        live_hint(
            ui,
            live,
            "Press buttons on the controller to see them light up.",
        );
        ui.add_space(10.0);
        for (title, keys) in GROUPS {
            ui.label(RichText::new(title).size(13.0).color(MUTED));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for key in keys {
                    let sel = cur == *key;
                    let label =
                        RichText::new(short_key(key))
                            .size(14.0)
                            .color(if sel { BG } else { TEXT });
                    let chip = Button::new(label)
                        .fill(if sel { ACCENT } else { RAISED })
                        .corner_radius(6)
                        .min_size(vec2(76.0, 32.0));
                    if ui.add(chip).on_hover_text(key_label(key)).clicked() {
                        set(doc, &path, Value::from(*key));
                    }
                }
            });
            ui.add_space(6.0);
        }
        ui.add_space(4.0);
        let def = default_of(b);
        if ui
            .add_enabled(
                cur != def,
                Button::new(format!("Restore default ({})", short_key(def))),
            )
            .clicked()
        {
            set(doc, &path, Value::from(def));
        }
    });
    ui.allocate_rect(full, Sense::hover());
}

fn sticks_view(ui: &mut Ui, doc: &mut Value, s: &str, stick: &mut usize, live: &State) {
    let (full, area, side_panel) = split(ui, 400.0, false);
    let pad = Pad::fit(area.shrink(16.0));
    let painter = ui.painter_at(area);
    controller::front(&painter, &pad, None, Some(live));
    for (i, (x, y)) in [controller::LS, controller::RS].into_iter().enumerate() {
        let c = pad.p(x, y);
        let resp = ui.interact(
            Rect::from_center_size(c, Vec2::splat(pad.s(170.0))),
            ui.scope_id().with(("stick", i)),
            Sense::click(),
        );
        if resp.clicked() {
            *stick = i;
        }
        if *stick == i {
            painter.circle_stroke(c, pad.s(92.0), Stroke::new(3.0, ACCENT));
        } else if resp.hovered() {
            painter.circle_stroke(c, pad.s(92.0), Stroke::new(2.0, WHITE));
        }
    }
    panel(ui, side_panel, |ui| {
        segmented(ui, stick, &[(0, "L Stick"), (1, "R Stick")]);
        ui.add_space(14.0);
        let which = if *stick == 0 { "left" } else { "right" };
        heading(ui, "Dead Zone");
        hint(ui, "Where the stick starts and stops responding (0–128).");
        let range = |doc: &Value| {
            let at = |k: &str, d: u64| {
                get(doc, &format!("{s}/sticks/{which}_{k}"))
                    .as_u64()
                    .unwrap_or(d)
                    .min(128) as f32
                    / 128.0
            };
            (at("start", 0), at("end", 128))
        };
        stick_canvas(ui, live.sticks[*stick], range(doc), live.connected);
        doc_range(ui, doc, &format!("{s}/sticks"), which, 128);
        live_hint(ui, live, "Move the stick to see it against the dead zone.");
        ui.add_space(12.0);
        ui.separator();
        let f = format!("{s}/special/features");
        let tag = if *stick == 0 { "LS" } else { "RS" };
        row(ui, "Invert X-Axis", |ui| {
            feature_toggle(ui, doc, &f, &format!("invert_{tag}_X"))
        });
        row(ui, "Invert Y-Axis", |ui| {
            feature_toggle(ui, doc, &f, &format!("invert_{tag}_Y"))
        });
        ui.separator();
        row(ui, "Swap the left and right joysticks", |ui| {
            feature_toggle(ui, doc, &f, "swap_sticks")
        });
        row(ui, "Swap D-pad and left joystick", |ui| {
            feature_toggle(ui, doc, &f, "swap_LS_dpad")
        });
    });
    ui.allocate_rect(full, Sense::hover());
}

fn triggers_view(ui: &mut Ui, doc: &mut Value, s: &str, live: &State) {
    let (full, area, side_panel) = split(ui, 400.0, false);
    let pad = Pad::fit_top(area.shrink(16.0));
    let painter = ui.painter_at(area);
    controller::top(&painter, &pad, Some(live));
    for spot in controller::top_spots(&pad) {
        if ui
            .interact(
                spot.rect,
                ui.scope_id().with(("trigger", spot.button)),
                Sense::hover(),
            )
            .hovered()
        {
            controller::highlight(&painter, &spot, WHITE);
        }
    }
    panel(ui, side_panel, |ui| {
        let base = format!("{s}/triggers");
        for (i, (title, which, tip)) in [
            (
                "L Trigger",
                "left",
                "Where LT starts and reaches full press (0–255).",
            ),
            (
                "R Trigger",
                "right",
                "Where RT starts and reaches full press (0–255).",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            heading(ui, title);
            hint(ui, tip);
            let at = |k: &str, d: u64| {
                get(doc, &format!("{base}/{which}_{k}"))
                    .as_u64()
                    .unwrap_or(d)
                    .min(255) as f32
                    / 255.0
            };
            trigger_gauge(
                ui,
                live.triggers[i],
                (at("start", 0), at("end", 255)),
                live.connected,
            );
            doc_range(ui, doc, &base, which, 255);
            ui.add_space(14.0);
        }
        live_hint(ui, live, "Pull the triggers to see how far they travel.");
        ui.separator();
        row(ui, "Swap LT and RT", |ui| {
            feature_toggle(ui, doc, &format!("{s}/special/features"), "swap_triggers")
        });
    });
    ui.allocate_rect(full, Sense::hover());
}

fn live_hint(ui: &mut Ui, live: &State, text: &str) {
    if live.connected {
        ui.label(
            RichText::new(format!("● Live · {text}"))
                .size(12.5)
                .color(theme::GOOD),
        );
    } else {
        ui.label(RichText::new("Live input pauses while the window is not focused or the controller is not connected.").size(12.5).color(MUTED));
    }
}

fn stick_canvas(ui: &mut Ui, pos: [f32; 2], (lo, hi): (f32, f32), connected: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, theme::CARD);
    let c = rect.center();
    let r = rect.height() / 2.0 - 14.0;
    p.circle_stroke(c, r, Stroke::new(1.0, DIM));
    p.circle_filled(c, r * lo.min(hi), ACCENT.gamma_multiply(0.18));
    p.circle_stroke(c, r * lo.min(hi), Stroke::new(1.0, ACCENT));
    p.circle_stroke(
        c,
        r * hi.max(lo),
        Stroke::new(1.0, ACCENT.gamma_multiply(0.6)),
    );
    p.line_segment(
        [c - vec2(r, 0.0), c + vec2(r, 0.0)],
        Stroke::new(1.0, TRACK),
    );
    p.line_segment(
        [c - vec2(0.0, r), c + vec2(0.0, r)],
        Stroke::new(1.0, TRACK),
    );
    if connected {
        let v = vec2(pos[0], pos[1]);
        let dot = c + v * r;
        p.circle_filled(dot, 6.0, if v.length() < lo { DIM } else { ACCENT });
        let text = format!("X {:+.2}\nY {:+.2}", pos[0], -pos[1]);
        p.text(
            rect.left_top() + vec2(12.0, 10.0),
            Align2::LEFT_TOP,
            text,
            FontId::monospace(12.0),
            MUTED,
        );
    }
}

fn trigger_gauge(ui: &mut Ui, value: f32, (lo, hi): (f32, f32), connected: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter_at(rect);
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 12.0));
    p.rect_filled(bar, 6.0, TRACK);
    let x = |f: f32| egui::lerp(bar.left()..=bar.right(), f.clamp(0.0, 1.0));
    p.rect_filled(
        Rect::from_min_max(
            pos2(x(lo.min(hi)), bar.top()),
            pos2(x(hi.max(lo)), bar.bottom()),
        ),
        6.0,
        ACCENT.gamma_multiply(0.3),
    );
    if connected {
        p.rect_filled(
            Rect::from_min_max(bar.min, pos2(x(value), bar.bottom())),
            6.0,
            ACCENT,
        );
        p.text(
            pos2(bar.right(), rect.top()),
            Align2::RIGHT_TOP,
            format!("{:.0}%", value * 100.0),
            FontId::proportional(11.0),
            MUTED,
        );
    }
    for f in [lo, hi] {
        p.line_segment(
            [
                pos2(x(f), rect.top() + 4.0),
                pos2(x(f), rect.bottom() - 4.0),
            ],
            Stroke::new(2.0, WHITE),
        );
    }
}

fn vibration_view(
    ui: &mut Ui,
    doc: &mut Value,
    s: &str,
    live: &State,
    ready: bool,
) -> Option<[u8; 2]> {
    let mut test = None;
    let strength = |doc: &Value, side: &str| {
        (get(doc, &format!("{s}/rumble/{side}"))
            .as_f64()
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
            * 255.0)
            .round() as u8
    };
    let (full, area, side_panel) = split(ui, 400.0, false);
    let pad = Pad::fit(area.shrink(16.0));
    let painter = ui.painter_at(area);
    controller::front(&painter, &pad, None, Some(live));
    let level = |which: &str| {
        get(doc, &format!("{s}/rumble/{which}"))
            .as_f64()
            .unwrap_or(0.0) as f32
    };
    controller::rumble(&painter, &pad, [level("left"), level("right")]);
    panel(ui, side_panel, |ui| {
        for (title, side) in [("L Vibration", "left"), ("R Vibration", "right")] {
            ui.horizontal(|ui| {
                heading(ui, title);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = Button::new("Test")
                        .corner_radius(12)
                        .min_size(vec2(64.0, 26.0));
                    if ui
                        .add_enabled(ready, button)
                        .on_hover_text("Run this motor for one second at this strength")
                        .clicked()
                    {
                        let level = strength(doc, side);
                        test = Some(if side == "left" {
                            [level, 0]
                        } else {
                            [0, level]
                        });
                    }
                });
            });
            doc_level(ui, doc, &format!("{s}/rumble/{side}"));
            ui.add_space(10.0);
        }
        live_hint(
            ui,
            live,
            "Pull LT or RT to feel the left or right motor at the strength set here.",
        );
        ui.add_space(6.0);
        ui.separator();
        row(ui, "Trigger Follows Motor Vibration", |ui| {
            feature_toggle(ui, doc, &format!("{s}/special/features"), "trigger_rumble")
        });
        ui.add_space(8.0);
        egui::CollapsingHeader::new("XInput rumble range").show(ui, |ui| {
            hint(ui, "The range of game rumble values each motor responds to (the app's defaults are 1 and 100).");
            ui.label("Left motor");
            doc_range(ui, doc, &format!("{s}/xinput_rumble"), "left", 100);
            ui.label("Right motor");
            doc_range(ui, doc, &format!("{s}/xinput_rumble"), "right", 100);
        });
    });
    ui.allocate_rect(full, Sense::hover());
    test
}

fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn ring_preview(doc: &Value, s: &str, mode: Theme, t: f64) -> Vec<Color32> {
    let p = |rest: &str| format!("{s}/{rest}");
    match mode {
        Theme::Dynamic => {
            let (c, bg) = (
                rgb(doc, &p("led_dynamic/color")),
                rgb(doc, &p("led_dynamic/bg_color")),
            );
            (0..24)
                .map(|i| {
                    mix(
                        bg,
                        c,
                        ((t * 1.6 + f64::from(i) * 0.26).sin() * 0.5 + 0.5) as f32,
                    )
                })
                .collect()
        }
        Theme::Hotwheel => {
            let (c, bg) = (
                rgb(doc, &p("led_hotwheel/color")),
                rgb(doc, &p("led_hotwheel/bg_color")),
            );
            let speed = get(doc, &p("led_hotwheel/speed"))
                .as_u64()
                .unwrap_or(7)
                .min(20) as f64;
            let head = (t * (2.0 + speed)).rem_euclid(12.0);
            (0..24)
                .map(|i| {
                    if (f64::from(i % 12) - head).rem_euclid(12.0) < 2.5 {
                        c
                    } else {
                        bg
                    }
                })
                .collect()
        }
        Theme::Custom => (0..24)
            .map(|i| rgb(doc, &p(&format!("led_single/colors/{i}"))))
            .collect(),
        Theme::Off => vec![Color32::from_rgb(0x48, 0x48, 0x4C); 24],
    }
}

fn lights_view(
    ui: &mut Ui,
    doc: &mut Value,
    s: &str,
    mode: &mut Theme,
    led: &mut usize,
    ready: bool,
    live: &State,
) -> Option<Theme> {
    let mut chosen = None;
    let (full, area, side_panel) = split(ui, 340.0, true);
    let t = ui.input(|i| i.time);
    let colors = ring_preview(doc, s, *mode, t);
    let pad = Pad::fit(area.shrink(16.0));
    let painter = ui.painter_at(area);
    let custom = *mode == Theme::Custom;
    let rings = Rings {
        left: &colors[..12],
        right: &colors[12..],
        selected: custom.then_some(*led),
    };
    controller::front(&painter, &pad, Some(&rings), Some(live));
    if custom {
        let resp = ui.interact(pad.bounds(), ui.scope_id().with("rings"), Sense::click());
        if resp.clicked()
            && let Some(pos) = resp.interact_pointer_pos()
            && let Some(i) = controller::ring_hit(&pad, pos, 12)
        {
            *led = i;
        }
    }
    if matches!(*mode, Theme::Dynamic | Theme::Hotwheel) {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    panel(ui, side_panel, |ui| {
        heading(ui, "Effect");
        let before = *mode;
        ComboBox::from_id_salt("effect")
            .width(ui.available_width())
            .selected_text(theme_label(*mode))
            .show_ui(ui, |ui| {
                for t in Theme::ALL {
                    ui.selectable_value(mode, t, theme_label(t));
                }
            });
        if *mode != before && ready {
            chosen = Some(*mode);
        }
        hint(
            ui,
            if ready {
                "The effect changes on the controller right away."
            } else {
                "Connect the controller to switch the effect."
            },
        );
        ui.add_space(12.0);
        let p = |rest: &str| format!("{s}/{rest}");
        let target = match *mode {
            Theme::Dynamic => {
                row(ui, "Color", |ui| color(ui, doc, &p("led_dynamic/color")));
                row(ui, "Background", |ui| {
                    color(ui, doc, &p("led_dynamic/bg_color"))
                });
                Some(p("led_dynamic/color"))
            }
            Theme::Hotwheel => {
                row(ui, "Color", |ui| color(ui, doc, &p("led_hotwheel/color")));
                row(ui, "Background", |ui| {
                    color(ui, doc, &p("led_hotwheel/bg_color"))
                });
                row(ui, "Speed", |ui| {
                    byte_drag(ui, doc, &p("led_hotwheel/speed"))
                });
                Some(p("led_hotwheel/color"))
            }
            Theme::Custom => {
                hint(ui, "Click an LED on the stick rings to pick it.");
                let lp = p(&format!("led_single/colors/{}", *led));
                row(ui, &format!("LED {}", *led + 1), |ui| color(ui, doc, &lp));
                if ui.button("Copy this colour to all LEDs").clicked() {
                    let c = rgb(doc, &lp);
                    for i in 0..24 {
                        set_rgb(doc, &p(&format!("led_single/colors/{i}")), c);
                    }
                }
                Some(lp)
            }
            Theme::Off => {
                hint(ui, "The lights are off.");
                None
            }
        };
        if let Some(tp) = target {
            ui.add_space(10.0);
            ui.label(RichText::new("Presets").size(13.0).color(MUTED));
            let cur = rgb(doc, &tp);
            ui.horizontal_wrapped(|ui| {
                for c in PRESETS {
                    if swatch(ui, c, cur == c).clicked() {
                        set_rgb(doc, &tp, c);
                    }
                }
            });
        }
        ui.add_space(12.0);
        hint(
            ui,
            "Colour changes are written to the controller as soon as you let go, like the official app.",
        );
    });
    ui.allocate_rect(full, Sense::hover());
    chosen
}

const MOTION_KEYS: [&str; 18] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "L3", "R3", "Up", "Down", "Left", "Right", "P1",
    "P2", "P3", "P4",
];

fn motion_key_options() -> impl Iterator<Item = (u32, &'static str)> {
    MOTION_KEYS
        .iter()
        .filter_map(|k| KEY_BITS.iter().find(|(_, n)| n == k).copied())
}

fn set_motion_mode(doc: &mut Value, p: &dyn Fn(&str) -> String, mode: u64) {
    set(doc, &p("mapping_type"), Value::from(mode));
    if mode == 0 {
        set(doc, &p("flag"), Value::from("disabled"));
        set(doc, &p("trigger_mode"), Value::from(0));
        set(doc, &p("keys_map"), Value::from("0x00000000"));
    } else {
        set(doc, &p("flag"), Value::from("enabled"));
        if !matches!(get(doc, &p("trigger_mode")).as_u64(), Some(1 | 2)) {
            set(doc, &p("trigger_mode"), Value::from(1));
        }
        if !motion_key_options().any(|(b, _)| b == key_bits(doc, &p("keys_map"))) {
            let default = if mode == 2 { 0x4000 } else { 0x8000 };
            set(doc, &p("keys_map"), Value::from(format!("0x{default:08x}")));
        }
    }
    for (field, low, high, fallback) in
        [("sensitivity", 1, 10, 10), ("dead_compensate", 0, 100, 40)]
    {
        let v = get(doc, &p(field)).as_u64().unwrap_or(fallback);
        if !(low..=high).contains(&v) {
            set(doc, &p(field), Value::from(fallback));
        }
    }
}

fn motion_view(ui: &mut Ui, doc: &mut Value, s: &str) {
    let p = |rest: &str| format!("{s}/sixaxis/{rest}");
    let raw = get(doc, &p("mapping_type")).as_u64().unwrap_or(255);
    let blank = !matches!(raw, 0..=2);
    if blank {
        Frame::new()
            .fill(RAISED)
            .corner_radius(8)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.label(
                RichText::new(
                    "This profile's motion settings are blank, so every button turns motion on. \
                     Pick Off or a stick below to fix it, then press Sync.",
                )
                .color(WARN),
            );
            });
        ui.add_space(12.0);
    }
    let w = ((ui.available_width() - 48.0) / 3.0).max(220.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(w);
            card(ui, |ui| {
                heading(ui, "Map motion sensing to:");
                let mut mode = raw;
                segmented(ui, &mut mode, &[(0, "Off"), (2, "L stick"), (1, "R stick")]);
                if mode != raw {
                    set_motion_mode(doc, &p, mode);
                }
                hint(
                    ui,
                    "Tilting the controller moves the chosen stick while motion is enabled.",
                );
            });
        });
        let on = matches!(get(doc, &p("mapping_type")).as_u64(), Some(1 | 2));
        ui.vertical(|ui| {
            ui.set_width(w);
            card(ui, |ui| {
                heading(ui, "Enable method");
                ui.add_enabled_ui(on, |ui| {
                    let mut method = get(doc, &p("trigger_mode")).as_u64().unwrap_or(0);
                    for (value, label) in [
                        (1, "Press and hold to enable"),
                        (2, "Press once to enable/disable"),
                    ] {
                        if ui.radio_value(&mut method, value, label).changed() {
                            set(doc, &p("trigger_mode"), Value::from(method));
                        }
                    }
                    ui.add_space(8.0);
                    let bits = key_bits(doc, &p("keys_map"));
                    let name = motion_key_options()
                        .find(|(b, _)| *b == bits)
                        .map_or_else(|| "Choose…".to_string(), |(_, n)| button_label(n));
                    row(ui, "Enable button", |ui| {
                        ComboBox::from_id_salt("motion-key")
                            .width(170.0)
                            .selected_text(name)
                            .show_ui(ui, |ui| {
                                for (bit, label) in motion_key_options() {
                                    if ui
                                        .selectable_label(bits == bit, button_label(label))
                                        .clicked()
                                    {
                                        set(
                                            doc,
                                            &p("keys_map"),
                                            Value::from(format!("0x{bit:08x}")),
                                        );
                                    }
                                }
                            });
                    });
                });
                if !on {
                    hint(ui, "Pick a stick first.");
                }
            });
        });
        ui.vertical(|ui| {
            ui.set_width(w);
            card(ui, |ui| {
                heading(ui, "Data");
                ui.add_enabled_ui(on, |ui| {
                    for (field, label, low, high, fallback, note) in [
                        (
                            "sensitivity",
                            "Sensitivity",
                            1u64,
                            10u64,
                            10u64,
                            "Higher values respond faster, lower values improve stability.",
                        ),
                        (
                            "dead_compensate",
                            "Dead zone compensation",
                            0,
                            100,
                            40,
                            "Adjust to enhance stability and reduce unintended actions.",
                        ),
                    ] {
                        let mut v = get(doc, &p(field))
                            .as_u64()
                            .unwrap_or(fallback)
                            .clamp(low, high);
                        ui.label(RichText::new(label).color(TEXT));
                        if ui.add(egui::Slider::new(&mut v, low..=high)).changed() {
                            set(doc, &p(field), Value::from(v));
                        }
                        hint(ui, note);
                        ui.add_space(8.0);
                    }
                });
            });
        });
    });
}

fn key_bits(doc: &Value, path: &str) -> u32 {
    let t = text(doc, path);
    u32::from_str_radix(t.trim_start_matches("0x"), 16).unwrap_or(0)
}

fn macros_view(ui: &mut Ui, doc: &mut Value, s: &str) {
    card(ui, |ui| {
        heading(ui, "Macros");
        hint(
            ui,
            "Read only: the macro steps live outside the config record, so they cannot be edited here yet.",
        );
        ui.add_space(8.0);
        Grid::new("macros")
            .num_columns(5)
            .striped(true)
            .spacing([28.0, 8.0])
            .show(ui, |ui| {
                for h in ["#", "Name", "Steps", "Repeats", "Interval"] {
                    ui.label(RichText::new(h).color(WHITE).strong());
                }
                ui.end_row();
                for r in 0..4 {
                    let p = |rest: &str| format!("{s}/macros/records/{r}/{rest}");
                    ui.label((r + 1).to_string());
                    let name = text(doc, &p("name"));
                    ui.label(if name.is_empty() {
                        "—".to_string()
                    } else {
                        name
                    });
                    ui.label(get(doc, &p("max_steps")).to_string());
                    ui.label(get(doc, &p("cycles_num")).to_string());
                    ui.label(format!("{} ms", get(doc, &p("interval_ms"))));
                    ui.end_row();
                }
            });
    });
}

use std::ops::Range;
use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::error::{Error, Result};
use crate::protocol::{CFG_SIZE, crc16};

pub const SLOTS: usize = 3;
pub const BUTTONS: [&str; 22] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "L3", "R3", "Select", "Start", "Star", "Home",
    "Up", "Down", "Left", "Right", "P1", "P2", "P3", "P4",
];
pub const FLAGS: &[(u32, &str)] = &[
    (0x2020_0911, "enabled"),
    (0x2019_0000, "disabled"),
    (0, "off"),
];
pub const KEYCODES: &[(u32, &str)] = &[
    (0, "None"),
    (0x1, "Start"),
    (0x2, "L3"),
    (0x4, "R3"),
    (0x8, "Select"),
    (0x10, "X"),
    (0x20, "Y"),
    (0x40, "Right"),
    (0x80, "Left"),
    (0x100, "Down"),
    (0x200, "Up"),
    (0x400, "LB"),
    (0x800, "RB"),
    (0x1000, "B"),
    (0x2000, "A"),
    (0x4000, "LT"),
    (0x8000, "RT"),
    (0x10000, "Menu"),
    (0x20000, "Home"),
    (0x10_0000, "P5"),
    (0x20_0000, "P3"),
    (0x40_0000, "Screenshot"),
    (0x80_0000, "TurboSingle"),
    (0x100_0000, "TurboAuto"),
    (0x200_0000, "P1"),
    (0x400_0000, "P2"),
    (0x4000_0000, "P4"),
    (0x0800_0001, "RS_Up"),
    (0x0800_0002, "RS_Down"),
    (0x0800_0004, "RS_Left"),
    (0x0800_0008, "RS_Right"),
    (0x0800_0010, "LS_Up"),
    (0x0800_0020, "LS_Down"),
    (0x0800_0040, "LS_Left"),
    (0x0800_0080, "LS_Right"),
];
pub const FEATURES: &[(u32, &str)] = &[
    (0x1, "invert_LS_X"),
    (0x2, "invert_LS_Y"),
    (0x4, "invert_RS_X"),
    (0x8, "invert_RS_Y"),
    (0x10, "swap_sticks"),
    (0x80, "swap_triggers"),
    (0x100, "swap_LS_dpad"),
    (0x8000, "trigger_rumble"),
];
const CRC_FIELD: Range<usize> = 12..16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    U8,
    U16,
    U32,
    F32,
    Name,
    Flag,
    Key,
    Features,
    Hex,
    Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seg {
    Key(&'static str),
    Index(usize),
}

struct Field {
    path: Vec<Seg>,
    offset: usize,
    kind: Kind,
}

static FIELDS: LazyLock<Vec<Field>> = LazyLock::new(fields);

fn at(base: &[Seg], rest: &[Seg]) -> Vec<Seg> {
    base.iter().chain(rest).copied().collect()
}

fn fields() -> Vec<Field> {
    use Kind::*;
    use Seg::{Index as I, Key as K};
    let mut f = Vec::new();
    let mut push = |path: Vec<Seg>, offset: usize, kind: Kind| f.push(Field { path, offset, kind });
    push(vec![K("crc_value")], 12, U32);
    push(vec![K("gamepad_mode")], 16, U16);
    push(vec![K("cur_slot")], 18, U16);
    for s in 0..SLOTS {
        let slot = [K("slots"), I(s)];
        push(at(&slot, &[K("flag")]), 4 * s, Flag);
        push(at(&slot, &[K("name")]), 20 + 32 * s, Name);
        let o = 116 + 12 * s;
        push(at(&slot, &[K("rumble"), K("flag")]), o, Flag);
        push(at(&slot, &[K("rumble"), K("left")]), o + 4, F32);
        push(at(&slot, &[K("rumble"), K("right")]), o + 8, F32);
        for (section, base) in [("sticks", 152), ("triggers", 176), ("xinput_rumble", 1148)] {
            let o = base + 8 * s;
            push(at(&slot, &[K(section), K("flag")]), o, Flag);
            push(at(&slot, &[K(section), K("left_start")]), o + 4, U8);
            push(at(&slot, &[K(section), K("left_end")]), o + 5, U8);
            push(at(&slot, &[K(section), K("right_start")]), o + 6, U8);
            push(at(&slot, &[K(section), K("right_end")]), o + 7, U8);
        }
        let o = 200 + 8 * s;
        push(at(&slot, &[K("special"), K("flag")]), o, Flag);
        push(at(&slot, &[K("special"), K("features")]), o + 4, Features);
        let o = 224 + 92 * s;
        push(at(&slot, &[K("mapping"), K("flag")]), o, Flag);
        for (n, button) in BUTTONS.iter().enumerate() {
            push(at(&slot, &[K("mapping"), K(button)]), o + 4 + 4 * n, Key);
        }
        let o = 500 + 216 * s;
        push(at(&slot, &[K("macros"), K("flag")]), o, Flag);
        push(at(&slot, &[K("macros"), K("total_cnt")]), o + 4, U8);
        for r in 0..4 {
            let rec = at(&slot, &[K("macros"), K("records"), I(r)]);
            let ro = o + 8 + 52 * r;
            push(at(&rec, &[K("name")]), ro, Name);
            push(at(&rec, &[K("gamepad_mode")]), ro + 32, U8);
            push(at(&rec, &[K("special_flag")]), ro + 33, U8);
            push(at(&rec, &[K("max_steps")]), ro + 34, U16);
            push(at(&rec, &[K("offset")]), ro + 36, U16);
            push(at(&rec, &[K("key_map")]), ro + 40, Hex);
            push(at(&rec, &[K("cycles_num")]), ro + 44, U32);
            push(at(&rec, &[K("interval_ms")]), ro + 48, U32);
        }
        let o = 1172 + 12 * s;
        push(at(&slot, &[K("sixaxis"), K("flag")]), o, Flag);
        push(at(&slot, &[K("sixaxis"), K("keys_map")]), o + 4, Hex);
        push(at(&slot, &[K("sixaxis"), K("trigger_mode")]), o + 8, U8);
        push(at(&slot, &[K("sixaxis"), K("sensitivity")]), o + 9, U8);
        push(at(&slot, &[K("sixaxis"), K("dead_compensate")]), o + 10, U8);
        push(at(&slot, &[K("sixaxis"), K("mapping_type")]), o + 11, U8);
        let o = 1208 + 12 * s;
        push(at(&slot, &[K("led_dynamic"), K("flag")]), o, Flag);
        push(at(&slot, &[K("led_dynamic"), K("color")]), o + 4, Color);
        push(at(&slot, &[K("led_dynamic"), K("bg_color")]), o + 8, Color);
        let o = 1244 + 16 * s;
        push(at(&slot, &[K("led_hotwheel"), K("flag")]), o, Flag);
        push(at(&slot, &[K("led_hotwheel"), K("color")]), o + 4, Color);
        push(at(&slot, &[K("led_hotwheel"), K("bg_color")]), o + 8, Color);
        push(at(&slot, &[K("led_hotwheel"), K("speed")]), o + 12, U8);
        let o = 1292 + 100 * s;
        push(at(&slot, &[K("led_single"), K("flag")]), o, Flag);
        for i in 0..24 {
            push(
                at(&slot, &[K("led_single"), K("colors"), I(i)]),
                o + 4 + 4 * i,
                Color,
            );
        }
    }
    f
}

fn path_string(path: &[Seg]) -> String {
    path.iter()
        .map(|s| match s {
            Seg::Key(k) => (*k).to_string(),
            Seg::Index(i) => i.to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn u32_at(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn round4(v: f64) -> f64 {
    format!("{v:.4}").parse().unwrap_or(v)
}

fn name_or_hex(table: &[(u32, &str)], v: u32) -> Value {
    match table.iter().find(|(code, _)| *code == v) {
        Some((_, name)) => Value::from(*name),
        None => Value::from(format!("0x{v:08x}")),
    }
}

fn decode_name(raw: &[u8]) -> String {
    if raw.contains(&0xFF) {
        return String::new();
    }
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn get(buf: &[u8], off: usize, kind: Kind) -> Value {
    match kind {
        Kind::U8 => Value::from(buf[off]),
        Kind::U16 => Value::from(u16::from_le_bytes([buf[off], buf[off + 1]])),
        Kind::U32 => Value::from(u32_at(buf, off)),
        Kind::F32 => {
            let v = f32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
            if v.is_finite() {
                Value::from(round4(f64::from(v)))
            } else {
                Value::Null
            }
        }
        Kind::Name => Value::from(decode_name(&buf[off..off + 32])),
        Kind::Flag => name_or_hex(FLAGS, u32_at(buf, off)),
        Kind::Key => name_or_hex(KEYCODES, u32_at(buf, off)),
        Kind::Features => {
            let v = u32_at(buf, off);
            if v == u32::MAX {
                return Value::from("0xffffffff");
            }
            let known = FEATURES.iter().fold(0, |acc, (bit, _)| acc | bit);
            let mut names: Vec<Value> = FEATURES
                .iter()
                .filter(|(bit, _)| v & bit != 0)
                .map(|(_, n)| Value::from(*n))
                .collect();
            let rest = v & !known;
            if rest != 0 {
                names.push(Value::from(format!("0x{rest:08x}")));
            }
            Value::Array(names)
        }
        Kind::Hex => Value::from(format!("0x{:08x}", u32_at(buf, off))),
        Kind::Color => Value::from(format!("#{:06x}", u32_at(buf, off))),
    }
}

fn field_error(path: &[Seg], message: impl Into<String>) -> Error {
    Error::Field {
        path: path_string(path),
        message: message.into(),
    }
}

fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim();
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u32::from_str_radix(s, 16).ok()
}

fn int_of(val: &Value) -> Option<i128> {
    match val {
        Value::Number(n) => n
            .as_i64()
            .map(i128::from)
            .or_else(|| n.as_u64().map(i128::from))
            .or_else(|| n.as_f64().map(|f| f.trunc() as i128)),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(i128::from(*b)),
        _ => None,
    }
}

fn uint<T: TryFrom<i128>>(val: &Value, path: &[Seg]) -> Result<T> {
    let n =
        int_of(val).ok_or_else(|| field_error(path, format!("expected an integer, got {val}")))?;
    T::try_from(n).map_err(|_| field_error(path, format!("{n} is out of range")))
}

fn code_of(table: &[(u32, &str)], val: &Value, path: &[Seg]) -> Result<u32> {
    match val {
        Value::String(s) => table
            .iter()
            .find(|(_, name)| name == s)
            .map(|(code, _)| *code)
            .or_else(|| parse_hex(s))
            .ok_or_else(|| field_error(path, format!("unknown value {s:?}"))),
        _ => uint(val, path),
    }
}

fn put(buf: &mut [u8], off: usize, kind: Kind, val: &Value, path: &[Seg]) -> Result<()> {
    let word = match kind {
        Kind::U8 => {
            buf[off] = uint(val, path)?;
            return Ok(());
        }
        Kind::U16 => {
            buf[off..off + 2].copy_from_slice(&uint::<u16>(val, path)?.to_le_bytes());
            return Ok(());
        }
        Kind::F32 => {
            let v = match val {
                Value::Null => f32::NAN,
                Value::Number(n) => n.as_f64().unwrap_or(f64::NAN) as f32,
                Value::String(s) => s
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| field_error(path, format!("expected a number, got {s:?}")))?
                    as f32,
                _ => return Err(field_error(path, format!("expected a number, got {val}"))),
            };
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
            return Ok(());
        }
        Kind::Name => {
            let s = val
                .as_str()
                .ok_or_else(|| field_error(path, format!("expected a string, got {val}")))?;
            let mut raw: Vec<u8> = s
                .chars()
                .take(16)
                .collect::<String>()
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect();
            raw.truncate(32);
            raw.resize(32, 0);
            buf[off..off + 32].copy_from_slice(&raw);
            return Ok(());
        }
        Kind::U32 => uint(val, path)?,
        Kind::Flag => code_of(FLAGS, val, path)?,
        Kind::Key => code_of(KEYCODES, val, path)?,
        Kind::Features => match val {
            Value::String(s) => {
                parse_hex(s).ok_or_else(|| field_error(path, format!("bad hex {s:?}")))?
            }
            Value::Array(items) => items
                .iter()
                .try_fold(0, |acc, x| code_of(FEATURES, x, path).map(|c| acc | c))?,
            _ => uint(val, path)?,
        },
        Kind::Hex | Kind::Color => match val {
            Value::String(s) => parse_hex(s.trim_start_matches('#'))
                .ok_or_else(|| field_error(path, format!("bad hex {s:?}")))?,
            _ => uint(val, path)?,
        },
    };
    buf[off..off + 4].copy_from_slice(&word.to_le_bytes());
    Ok(())
}

fn child_mut(node: &mut Value, seg: Seg, empty: Value) -> &mut Value {
    match seg {
        Seg::Key(k) => {
            if !node.is_object() {
                *node = Value::Object(Map::new());
            }
            match node {
                Value::Object(map) => map.entry(k).or_insert(empty),
                _ => unreachable!(),
            }
        }
        Seg::Index(i) => {
            if !node.is_array() {
                *node = Value::Array(Vec::new());
            }
            match node {
                Value::Array(arr) => {
                    if arr.len() <= i {
                        arr.resize(i + 1, empty);
                    }
                    &mut arr[i]
                }
                _ => unreachable!(),
            }
        }
    }
}

fn set_path(root: &mut Value, path: &[Seg], v: Value) {
    let mut cur = root;
    for (n, seg) in path.iter().enumerate() {
        let empty = match path.get(n + 1) {
            Some(Seg::Index(_)) => Value::Array(Vec::new()),
            Some(Seg::Key(_)) => Value::Object(Map::new()),
            None => Value::Null,
        };
        cur = child_mut(cur, *seg, empty);
    }
    *cur = v;
}

fn lookup<'a>(doc: &'a Value, path: &[Seg]) -> Option<&'a Value> {
    path.iter().try_fold(doc, |node, seg| match seg {
        Seg::Key(k) => node.get(k),
        Seg::Index(i) => node.get(i),
    })
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_u64(), y.as_u64()) {
            (Some(p), Some(q)) => p == q,
            _ => x.as_f64() == y.as_f64(),
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_value(p, q))
        }
        _ => a == b,
    }
}

fn check_size(buf: &[u8]) -> Result<()> {
    if buf.len() == CFG_SIZE {
        Ok(())
    } else {
        Err(Error::RecordSize(buf.len()))
    }
}

pub fn decode(buf: &[u8]) -> Result<Value> {
    check_size(buf)?;
    let mut root = Value::Object(Map::new());
    for f in FIELDS.iter() {
        set_path(&mut root, &f.path, get(buf, f.offset, f.kind));
    }
    Ok(root)
}

pub fn encode(doc: &Value, base: &[u8]) -> Result<(Vec<u8>, Vec<String>)> {
    encode_where(doc, base, |_| true)
}

pub fn encode_where(
    doc: &Value,
    base: &[u8],
    keep: impl Fn(&str) -> bool,
) -> Result<(Vec<u8>, Vec<String>)> {
    let current = decode(base)?;
    let mut buf = base.to_vec();
    let mut changed = Vec::new();
    for f in FIELDS.iter().filter(|f| f.path != [Seg::Key("crc_value")]) {
        let path = path_string(&f.path);
        if !keep(&path) {
            continue;
        }
        let Some(new) = lookup(doc, &f.path) else {
            continue;
        };
        if lookup(&current, &f.path).is_some_and(|old| same_value(old, new)) {
            continue;
        }
        put(&mut buf, f.offset, f.kind, new, &f.path)?;
        changed.push(path);
    }
    let crc = u32::from(crc16(&buf));
    buf[CRC_FIELD].copy_from_slice(&crc.to_le_bytes());
    Ok((buf, changed))
}

pub fn changed_span(old: &[u8], new: &[u8]) -> Option<Range<usize>> {
    let differs = |i: &usize| old[*i] != new[*i] && !CRC_FIELD.contains(i);
    let first = (0..old.len().min(new.len())).find(differs)?;
    let last = (0..old.len().min(new.len())).rev().find(differs)?;
    Some(first..last + 1)
}

pub fn same(written: &[u8], read: &[u8], span: Option<Range<usize>>) -> bool {
    if written.len() != read.len() {
        return false;
    }
    let span = span.unwrap_or(0..written.len());
    written.get(span.clone()) == read.get(span)
}

pub fn default_mapping(gamepad_mode: u64) -> Vec<(&'static str, &'static str)> {
    let switch = gamepad_mode == 0;
    let ident = if switch {
        ["B", "A", "Y", "X"]
    } else {
        ["A", "B", "X", "Y"]
    };
    let star = if switch { "Screenshot" } else { "Menu" };
    let rest = [
        "LB", "RB", "LT", "RT", "L3", "R3", "Select", "Start", star, "Home", "Up", "Down", "Left",
        "Right",
    ];
    let keys = ident
        .into_iter()
        .chain(rest)
        .chain(std::iter::repeat_n("None", 4));
    BUTTONS.into_iter().zip(keys).collect()
}

pub fn default_slot(doc: &mut Value, n: usize, name: &str) -> Result<()> {
    if n >= SLOTS {
        return Err(Error::Field {
            path: format!("slots/{n}"),
            message: "slot must be 0, 1 or 2".into(),
        });
    }
    let mode = doc.get("gamepad_mode").cloned().unwrap_or(Value::from(3));
    let switch = mode.as_u64() == Some(0);
    let mut mapping = Map::new();
    mapping.insert("flag".into(), "enabled".into());
    for (button, key) in default_mapping(mode.as_u64().unwrap_or(3)) {
        mapping.insert(button.into(), key.into());
    }
    let trig = if switch { 77 } else { 0 };
    let on = "enabled";

    let slot = doc
        .get_mut("slots")
        .and_then(|s| s.get_mut(n))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::Field {
            path: format!("slots/{n}"),
            message: "missing slot".into(),
        })?;
    slot.insert("flag".into(), on.into());
    slot.insert("name".into(), name.into());
    slot.insert(
        "rumble".into(),
        json!({"flag": on, "left": 1.0, "right": 1.0}),
    );
    slot.insert(
        "sticks".into(),
        json!({"flag": on, "left_start": 17, "left_end": 128, "right_start": 17, "right_end": 128}),
    );
    slot.insert(
        "triggers".into(),
        json!({"flag": on, "left_start": trig, "left_end": 255, "right_start": trig, "right_end": 255}),
    );
    slot.insert(
        "xinput_rumble".into(),
        json!({"flag": on, "left_start": 1, "left_end": 100, "right_start": 1, "right_end": 100}),
    );
    slot.insert("special".into(), json!({"flag": on, "features": []}));
    slot.insert("mapping".into(), Value::Object(mapping));
    slot.insert("sixaxis".into(), motion_off());
    slot.insert(
        "led_dynamic".into(),
        json!({"flag": on, "color": "#260032", "bg_color": "#084e50"}),
    );
    slot.insert(
        "led_hotwheel".into(),
        json!({"flag": on, "color": "#cc6200", "bg_color": "#cc0000", "speed": 7}),
    );
    slot.insert(
        "led_single".into(),
        json!({"flag": on, "colors": vec!["#7e3200"; 24]}),
    );
    let mut macros = slot
        .get("macros")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    macros.insert("flag".into(), on.into());
    macros.insert("total_cnt".into(), 0.into());
    let record = json!({"name": "", "gamepad_mode": mode, "special_flag": 0, "max_steps": 0, "offset": 0,
                        "key_map": "0x00000000", "cycles_num": 0, "interval_ms": 0});
    macros.insert("records".into(), Value::Array(vec![record; 4]));
    slot.insert("macros".into(), Value::Object(macros));
    Ok(())
}

pub fn motion_off() -> Value {
    json!({"flag": "disabled", "keys_map": "0x00000000", "trigger_mode": 0, "sensitivity": 10, "dead_compensate": 40,
           "mapping_type": 0})
}

pub fn cur_slot(buf: &[u8]) -> Option<u16> {
    (buf.len() >= 20).then(|| u16::from_le_bytes([buf[18], buf[19]]))
}

pub fn gamepad_mode(buf: &[u8]) -> Option<u16> {
    (buf.len() >= 18).then(|| u16::from_le_bytes([buf[16], buf[17]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn erased() -> Vec<u8> {
        vec![0xFF; CFG_SIZE]
    }

    #[test]
    fn table_covers_the_record_without_overlaps() {
        let mut owner = vec![None::<String>; CFG_SIZE];
        for f in FIELDS.iter() {
            let width = match f.kind {
                Kind::U8 => 1,
                Kind::U16 => 2,
                Kind::Name => 32,
                _ => 4,
            };
            for (b, slot) in owner.iter_mut().enumerate().skip(f.offset).take(width) {
                assert!(
                    slot.is_none(),
                    "{} overlaps {slot:?} at {b}",
                    path_string(&f.path)
                );
                *slot = Some(path_string(&f.path));
            }
        }
        let last = FIELDS.iter().map(|f| f.offset).max().unwrap();
        assert_eq!(last + 4, CFG_SIZE);
    }

    #[test]
    fn erased_record_decodes_like_the_original() {
        let doc = decode(&erased()).unwrap();
        assert_eq!(doc["slots"].as_array().unwrap().len(), 3);
        let s = &doc["slots"][1];
        assert_eq!(s["flag"], "0xffffffff");
        assert_eq!(s["name"], "");
        assert_eq!(s["rumble"]["left"], Value::Null);
        assert_eq!(s["special"]["features"], "0xffffffff");
        assert_eq!(s["mapping"]["A"], "0xffffffff");
        assert_eq!(s["led_single"]["colors"].as_array().unwrap().len(), 24);
        assert_eq!(s["led_single"]["colors"][0], "#ffffffff");
        assert_eq!(s["macros"]["records"].as_array().unwrap().len(), 4);
        let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["crc_value", "gamepad_mode", "cur_slot", "slots"]);
    }

    #[test]
    fn unchanged_doc_writes_nothing_but_the_crc() {
        let base = erased();
        let (new, changed) = encode(&decode(&base).unwrap(), &base).unwrap();
        assert!(changed.is_empty());
        assert_eq!(changed_span(&base, &new), None);
        assert_eq!(&new[..12], &base[..12]);
        assert_eq!(&new[16..], &base[16..]);
    }

    #[test]
    fn edits_touch_only_their_bytes() {
        let base = erased();
        let mut doc = decode(&base).unwrap();
        doc["slots"][2]["led_hotwheel"]["speed"] = 9.into();
        let (new, changed) = encode(&doc, &base).unwrap();
        assert_eq!(changed, ["slots/2/led_hotwheel/speed"]);
        let off = 1244 + 16 * 2 + 12;
        assert_eq!(changed_span(&base, &new), Some(off..off + 1));
        assert_eq!(new[off], 9);
    }

    #[test]
    fn unknown_feature_bits_survive() {
        let mut base = erased();
        let off = 200 + 4;
        base[off..off + 4].copy_from_slice(&(0x10u32 | 0x40 | 0x8000).to_le_bytes());
        let doc = decode(&base).unwrap();
        assert_eq!(
            doc["slots"][0]["special"]["features"],
            json!(["swap_sticks", "trigger_rumble", "0x00000040"])
        );
        let mut edited = doc.clone();
        edited["slots"][0]["special"]["features"] = json!(["swap_sticks", "0x00000040"]);
        let (new, _) = encode(&edited, &base).unwrap();
        assert_eq!(u32_at(&new, off), 0x50);
    }

    #[test]
    fn names_round_trip() {
        let base = erased();
        let mut doc = decode(&base).unwrap();
        doc["slots"][0]["name"] = "Wilds ✓ profile with a long name".into();
        let (new, _) = encode(&doc, &base).unwrap();
        assert_eq!(
            decode(&new).unwrap()["slots"][0]["name"],
            "Wilds ✓ profile "
        );
    }

    #[test]
    fn integer_and_float_forms_are_equal() {
        let mut base = erased();
        base[116 + 4..116 + 8].copy_from_slice(&1.0f32.to_le_bytes());
        let mut doc = decode(&base).unwrap();
        doc["slots"][0]["rumble"]["left"] = 1.into();
        let (_, changed) = encode(&doc, &base).unwrap();
        assert!(changed.is_empty());
    }

    #[test]
    fn default_slot_matches_the_app() {
        let mut base = erased();
        base[16..18].copy_from_slice(&3u16.to_le_bytes());
        let mut doc = decode(&base).unwrap();
        default_slot(&mut doc, 0, "Linux").unwrap();
        let (new, changed) = encode(&doc, &base).unwrap();
        assert!(!changed.is_empty());
        let back = decode(&new).unwrap();
        let s = &back["slots"][0];
        assert_eq!(s["flag"], "enabled");
        assert_eq!(s["name"], "Linux");
        assert_eq!(s["mapping"]["A"], "A");
        assert_eq!(s["mapping"]["Star"], "Menu");
        assert_eq!(s["mapping"]["P4"], "None");
        assert_eq!(s["sticks"]["left_start"], 17);
        assert_eq!(s["triggers"]["left_start"], 0);
        assert_eq!(s["rumble"]["right"], 1.0);
        assert_eq!(s["sixaxis"]["flag"], "disabled");
        assert_eq!(s["led_single"]["colors"][23], "#7e3200");
        assert_eq!(s["macros"]["records"][3]["gamepad_mode"], 3);
        assert_eq!(s["sixaxis"], motion_off());
        assert_eq!(back["slots"][1]["flag"], "0xffffffff");
        let (_, again) = encode(&back, &new).unwrap();
        assert!(again.is_empty());
    }

    #[test]
    fn switch_mode_defaults() {
        let mut base = erased();
        base[16..18].copy_from_slice(&0u16.to_le_bytes());
        let mut doc = decode(&base).unwrap();
        default_slot(&mut doc, 1, "Switch").unwrap();
        let s = &doc["slots"][1];
        assert_eq!(s["mapping"]["A"], "B");
        assert_eq!(s["mapping"]["Star"], "Screenshot");
        assert_eq!(s["triggers"]["left_start"], 77);
    }

    #[test]
    fn encode_where_only_writes_the_selected_fields() {
        let base = include_bytes!("../tests/fixtures/a.bin").to_vec();
        let mut doc = decode(&base).unwrap();
        let speed = doc["slots"][1]["led_hotwheel"]["speed"].as_u64().unwrap();
        doc["slots"][1]["led_hotwheel"]["speed"] = ((speed + 1) % 10).into();
        doc["slots"][1]["rumble"]["left"] = 0.25.into();
        let (buf, changed) = encode_where(&doc, &base, |p| p.starts_with("slots/1/led_")).unwrap();
        assert_eq!(changed, ["slots/1/led_hotwheel/speed"]);
        let back = decode(&buf).unwrap();
        assert_eq!(back["slots"][1]["led_hotwheel"]["speed"], (speed + 1) % 10);
        assert_eq!(
            back["slots"][1]["rumble"]["left"],
            decode(&base).unwrap()["slots"][1]["rumble"]["left"]
        );
    }

    #[test]
    fn bad_values_are_reported_with_their_path() {
        let base = erased();
        let mut doc = decode(&base).unwrap();
        doc["slots"][0]["mapping"]["A"] = "Jump".into();
        let err = encode(&doc, &base).unwrap_err().to_string();
        assert!(err.contains("slots/0/mapping/A"), "{err}");
    }
}

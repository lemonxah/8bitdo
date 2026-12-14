use serde_json::{Value, json};
use u2_core::record;

const A_BIN: &[u8] = include_bytes!("fixtures/a.bin");
const A_JSON: &str = include_str!("fixtures/a.json");
const B_BIN: &[u8] = include_bytes!("fixtures/b.bin");
const B_CHANGED: &str = include_str!("fixtures/b_changed.json");

#[test]
fn decode_matches_the_python_tool() {
    let ours = record::decode(A_BIN).unwrap();
    let theirs: Value = serde_json::from_str(A_JSON).unwrap();
    assert_eq!(
        serde_json::to_string(&ours).unwrap(),
        serde_json::to_string(&theirs).unwrap()
    );
    assert_eq!(serde_json::to_string_pretty(&ours).unwrap() + "\n", A_JSON);
}

#[test]
fn encode_matches_the_python_tool() {
    let mut doc = record::decode(A_BIN).unwrap();
    let python_motion = doc["slots"][1]["sixaxis"].clone();
    record::default_slot(&mut doc, 1, "Linux").unwrap();
    assert_eq!(doc["slots"][1]["sixaxis"], record::motion_off());
    doc["slots"][1]["sixaxis"] = python_motion;
    doc["slots"][1]["sixaxis"]["flag"] = "disabled".into();
    doc["slots"][1]["sixaxis"]["sensitivity"] = 10.into();
    doc["slots"][1]["sixaxis"]["dead_compensate"] = 40.into();
    let s = &mut doc["slots"][0];
    s["name"] = "Ünïcødé ✓ name that is long".into();
    s["special"]["features"] = json!(["invert_LS_X", "0x00000040"]);
    s["mapping"]["A"] = "B".into();
    s["mapping"]["B"] = "LS_Up".into();
    s["mapping"]["P1"] = "0x00000123".into();
    s["led_dynamic"]["color"] = "#123456".into();
    s["rumble"]["left"] = 0.5.into();
    s["sticks"]["left_start"] = 5.into();
    doc["cur_slot"] = 0.into();
    let (new, changed) = record::encode(&doc, A_BIN).unwrap();
    let expected: Vec<String> = serde_json::from_str(B_CHANGED).unwrap();
    assert_eq!(changed, expected);
    assert_eq!(new, B_BIN);
}

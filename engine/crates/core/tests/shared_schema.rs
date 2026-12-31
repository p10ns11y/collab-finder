//! Feature 6: the JSON Schemas in contract/schemas are the shared source of truth.
//! The Rust constants must equal the schema enums exactly (order included), so the
//! core, the lab surface and any other reader cannot drift apart silently.
use kanithanj_core::contract::{ACTIONS, AWAITS, LISTENERS, REQUIRED, STATUSES, STEPS, SYSTEMS};
use serde_json::Value;

fn schema(name: &str) -> Value {
    let p = format!("{}/../../contract/schemas/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).expect("schema readable")).expect("schema is JSON")
}

fn strings(v: &Value, ptr: &str) -> Vec<String> {
    v.pointer(ptr)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{ptr} missing"))
        .iter()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect()
}

fn same(rust: &[&str], schema: Vec<String>, what: &str) {
    assert_eq!(rust.iter().map(|s| s.to_string()).collect::<Vec<_>>(), schema, "{what} drifted from schema");
}

#[test]
fn event_enums_match_schema() {
    let e = schema("event.schema.json");
    same(&STEPS, strings(&e, "/properties/step/enum"), "steps");
    same(&STATUSES, strings(&e, "/properties/status/enum"), "statuses");
    same(&SYSTEMS, strings(&e, "/properties/system/enum"), "systems");
    same(&LISTENERS, strings(&e, "/properties/listener/enum"), "listeners");
}

#[test]
fn event_required_fields_match_schema() {
    let mut want = strings(&schema("event.schema.json"), "/required");
    want.sort();
    let mut got: Vec<_> = REQUIRED.iter().map(|s| s.to_string()).collect();
    got.sort();
    assert_eq!(got, want);
}

#[test]
fn action_enum_matches_schema() {
    same(&ACTIONS, strings(&schema("action.schema.json"), "/properties/action/enum"), "actions");
}

#[test]
fn needs_user_awaits_match_schema() {
    same(&AWAITS, strings(&schema("needs_user.schema.json"), "/properties/awaits/enum"), "awaits");
}

#[test]
fn every_schema_declares_draft_2020_12_and_an_id() {
    for n in ["event", "action", "needs_user", "focus_field"] {
        let s = schema(&format!("{n}.schema.json"));
        assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema", "{n}");
        assert!(s["$id"].as_str().is_some_and(|i| i.ends_with(&format!("{n}.schema.json"))), "{n}");
    }
}

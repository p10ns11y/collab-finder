//! Replay a synthetic scenario through the core and return the events it emits.
use crate::session::Session;
use serde_json::Value;

pub fn run_scenario(scenario: &Value) -> Result<Vec<Value>, String> {
    let mut s = Session::from_scenario(scenario)?;
    for item in scenario["items"].as_array().ok_or("scenario: items[] missing")? {
        s.step_item(item)?;
    }
    Ok(s.events().to_vec())
}

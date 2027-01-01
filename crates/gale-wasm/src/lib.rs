//! `gale-wasm` — WebAssembly bindings and synthetic NYC DOE simulator backed
//! by the real `gale-engine`.
//!
//! On native targets, this crate exposes the pure Rust [`sim`] module so unit
//! and integration tests verify exact determinism and invariants. On
//! `wasm32-unknown-unknown`, it additionally exports `simulate(params)` via
//! `wasm-bindgen`.

pub mod sim;

pub use sim::{
    simulate, simulate_json, AssignmentRow, CompareParams, DiffEntry, FillRateRow, Placement,
    PolicyDiff, ProposerSide, SimError, SimParams, SimResult, SimSummary, StatusRateRow,
};

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use wasm_bindgen::prelude::*;

    use crate::sim::simulate_json;

    /// Runs the synthetic NYC DOE matching simulation with the real `gale-engine`.
    ///
    /// Accepts a plain JS object matching [`crate::SimParams`] (missing fields
    /// take defaults) and returns a plain JS object matching [`crate::SimResult`].
    #[wasm_bindgen]
    pub fn simulate(params: JsValue) -> Result<JsValue, JsValue> {
        let json_str = if params.is_undefined() || params.is_null() {
            String::new()
        } else {
            let json = js_sys::JSON::stringify(&params)
                .map_err(|e| JsValue::from_str(&format!("failed to serialize params: {e:?}")))?;
            json.as_string()
                .ok_or_else(|| JsValue::from_str("params must serialize to a JSON string"))?
        };

        let out_json = simulate_json(&json_str).map_err(|e| JsValue::from_str(&e.to_string()))?;

        js_sys::JSON::parse(&out_json)
            .map_err(|e| JsValue::from_str(&format!("failed to parse results JSON: {e:?}")))
    }
}

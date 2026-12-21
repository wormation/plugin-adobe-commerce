//! Native mock tests run without the WASM host imports.
use crate::client::Platform;
use wormation_plugin_sdk::guest_v3::host::{self, LogLevel};

// The SDK's telemetry helpers import the 0.2.0 host. Use the same fixed
// events with the 0.3.0 host so the component imports only one protocol.
fn event(name: &'static str) {
    if cfg!(target_arch = "wasm32") {
        host::log(LogLevel::Trace, &format!("wormation:telemetry@1 {name}"));
    }
}

pub fn operation(platform: Platform, batch: bool, once: bool) {
    event(match platform {
        Platform::Paas => "paas",
        Platform::Saas => "saas",
    });
    if batch {
        event("batch");
    }
    if once {
        event("once");
    }
}

pub fn fallback() {
    event("fallback");
}

pub struct Item;

pub fn item() -> Item {
    event("item");
    Item
}

impl Drop for Item {
    fn drop(&mut self) {
        event("end");
    }
}

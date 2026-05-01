//! Integration tests run against the in-process mock host shipped by
//! `carbon-plugin-test`. The harness wires the same v-table the real
//! host uses, but stays in the test process — so we get fast,
//! debug-friendly tests that exercise the *full* command path
//! including MessagePack codec, error envelope shaping, and lifecycle.
//!
//! Build/run:
//!
//! ```sh
//! cargo test                # all
//! cargo test ping           # filter
//! cargo test -- --nocapture # see tracing output
//! ```

use carbon_plugin_test::{Harness, HarnessBuilder};
use pretty_assertions::assert_eq;

/// Spin up a fresh harness with the plugin's defaults — used by every
/// test that doesn't need to override config or permissions.
fn harness() -> Harness {
    HarnessBuilder::for_plugin(env!("CARGO_PKG_NAME"))
        .with_manifest_at("plugin.toml")
        .with_entry({{plugin_name}}::abi_entry)
        .grant_all_declared_permissions()
        .build()
        .expect("harness builds")
}

#[test]
fn ready_event_fires_on_load() {
    let mut h = harness();
    let evt = h.next_event_blocking("ready", std::time::Duration::from_millis(100))
        .expect("ready event");
    let payload: serde_json::Value = evt.decode().unwrap();
    assert_eq!(payload["plugin"], serde_json::json!(env!("CARGO_PKG_NAME")));
    assert_eq!(payload["version"], serde_json::json!(env!("CARGO_PKG_VERSION")));
}

#[test]
fn ping_returns_pong() {
    let mut h = harness();
    let reply: serde_json::Value = h.invoke_blocking("ping", &()).unwrap();
    assert_eq!(reply["message"], serde_json::json!("pong"));
    assert!(reply["calls"].as_u64().unwrap() >= 1);
}

#[test]
fn ping_increments_call_counter() {
    let mut h = harness();
    let r1: serde_json::Value = h.invoke_blocking("ping", &()).unwrap();
    let r2: serde_json::Value = h.invoke_blocking("ping", &()).unwrap();
    assert_eq!(
        r2["calls"].as_u64().unwrap() - r1["calls"].as_u64().unwrap(),
        1,
        "tick() runs exactly once per command"
    );
}

#[test]
fn echo_round_trip() {
    let mut h = harness();
    let reply: serde_json::Value =
        h.invoke_blocking("echo", &serde_json::json!({ "message": "héllo" })).unwrap();
    assert_eq!(reply["message"], serde_json::json!("héllo"));
    assert_eq!(reply["length"], serde_json::json!(5), "char count, not byte count");
    assert_eq!(reply["greeting"], serde_json::json!("hello"));
}

#[test]
fn echo_rejects_empty_message_with_structured_error() {
    let mut h = harness();
    let err = h.invoke_err_blocking("echo", &serde_json::json!({ "message": "" })).unwrap();
    assert_eq!(err.kind, "bad_args");
    assert!(err.message.contains("non-empty"));
}

#[test]
fn echo_rejects_unknown_fields() {
    // serde(deny_unknown_fields) on Args; this catches a typo in the
    // TS caller before it reaches business logic.
    let mut h = harness();
    let err = h.invoke_err_blocking(
        "echo",
        &serde_json::json!({ "message": "hi", "extra": 1 }),
    ).unwrap();
    assert_eq!(err.kind, "bad_args");
}

#[test]
fn unknown_command_replies_not_found() {
    let mut h = harness();
    let err = h.invoke_err_blocking("nope", &()).unwrap();
    assert_eq!(err.kind, "not_found");
}

#[test]
fn config_greeting_round_trips_through_echo() {
    let mut h = HarnessBuilder::for_plugin(env!("CARGO_PKG_NAME"))
        .with_manifest_at("plugin.toml")
        .with_entry({{plugin_name}}::abi_entry)
        .with_config(serde_json::json!({ "greeting": "howdy" }))
        .grant_all_declared_permissions()
        .build()
        .unwrap();
    let reply: serde_json::Value =
        h.invoke_blocking("echo", &serde_json::json!({ "message": "x" })).unwrap();
    assert_eq!(reply["greeting"], serde_json::json!("howdy"));
}

#[test]
fn hot_reload_preserves_call_counter() {
    let mut h = harness();
    h.invoke_blocking::<_, serde_json::Value>("ping", &()).unwrap();
    h.invoke_blocking::<_, serde_json::Value>("ping", &()).unwrap();
    h.invoke_blocking::<_, serde_json::Value>("ping", &()).unwrap();

    h.simulate_hot_reload().expect("hot reload");

    let reply: serde_json::Value = h.invoke_blocking("ping", &()).unwrap();
    assert_eq!(
        reply["calls"].as_u64().unwrap(),
        4,
        "Persist should restore the counter; the new instance ticks to 4"
    );
}

#[test]
fn unload_drops_state_cleanly() {
    let h = harness();
    drop(h); // explicit unload — Harness's Drop runs the lifecycle hooks
}

mod proptest_round_trips {
    //! Property tests for the codec layer. The mock host uses the same
    //! MessagePack codec as the real one, so these double as the
    //! plugin's "no panics on weird inputs" suite.

    use carbon_plugin_test::{Harness, HarnessBuilder};
    use proptest::prelude::*;

    fn h() -> Harness {
        HarnessBuilder::for_plugin(env!("CARGO_PKG_NAME"))
            .with_manifest_at("plugin.toml")
            .with_entry({{plugin_name}}::abi_entry)
            .grant_all_declared_permissions()
            .build()
            .unwrap()
    }

    proptest! {
        #[test]
        fn echo_never_panics_on_arbitrary_strings(s in ".{0,1024}") {
            let mut h = h();
            let _ = h.invoke_blocking::<_, serde_json::Value>(
                "echo",
                &serde_json::json!({ "message": s }),
            );
        }
    }
}

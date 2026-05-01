//! Integration tests for `my-plugin`.
//!
//! Use `nova::test::TestApp` — a headless harness that boots the engine
//! with no window and a stubbed renderer. Extension impls run for real;
//! only the GPU surface is faked.
//!
//! `TestApp` discovers plugins through the same inventory the production
//! engine uses, so this test file does NOT explicitly register the plugin —
//! it's already registered by linking against this crate.

use nova::test::TestApp;

#[tokio::test]
async fn ping_round_trips() {
    let app = TestApp::builder()
        .build()
        .await
        .expect("test app should boot");

    let echoed: String = app
        .invoke("my-plugin.ping", serde_json::json!({ "message": "hi" }))
        .await
        .expect("ping should succeed");

    assert_eq!(echoed, "hi");
}

#[tokio::test]
async fn read_without_permission_is_denied() {
    let app = TestApp::builder()
        // No capabilities granted on purpose.
        .build()
        .await
        .expect("test app should boot");

    let err = app
        .invoke::<String>("my-plugin.readClipboard", serde_json::json!({}))
        .await
        .expect_err("call should be rejected");

    assert!(err.is_permission_denied(), "got: {err:?}");
}

#[tokio::test]
async fn extension_inventory_finds_every_implemented_point() {
    let app = TestApp::builder()
        .build()
        .await
        .expect("test app should boot");

    let mounted = app.mounted_extension_points("my-plugin");

    // The expected set follows the folders under src/extensions/ — plus
    // `widgets` only if the feature is enabled in this build.
    let mut want = vec!["commands", "events", "lifecycle", "menus", "protocols", "themes"];
    #[cfg(feature = "widgets")] want.push("widgets");
    want.sort();

    let mut got: Vec<&str> = mounted.iter().map(String::as_str).collect();
    got.sort();
    assert_eq!(got, want);
}

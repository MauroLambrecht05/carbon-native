// Native credential storage via the `keyring` crate. Wraps:
//   - Windows: Credential Manager (wincred)
//   - macOS:   Keychain Services (Security framework)
//   - Linux:   Secret Service (libsecret) — falls back to keyutils
//              if D-Bus isn't available.
//
// Storage is keyed by (service, account) — `service` is typically the
// app's reverse-DNS or human name; `account` is the user-scoped key
// (e.g. "openai-api-key", "anthropic-token"). Password is an arbitrary
// UTF-8 string; binary blobs should be base64-encoded by the caller.

use anyhow::Result;
use keyring::Entry;
use rquickjs::{Context as JsContext, Function};

fn map<E: std::fmt::Display>(e: E) -> rquickjs::Error {
    rquickjs::Error::new_from_js_message("Error", "Error", e.to_string())
}

pub fn register(js_ctx: &JsContext) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let g = ctx.globals();

        g.set("__cm_keychain_set", Function::new(ctx.clone(), |service: String, account: String, password: String| -> rquickjs::Result<()> {
            let entry = Entry::new(&service, &account).map_err(map)?;
            entry.set_password(&password).map_err(map)
        })?)?;

        // Returns null when the entry doesn't exist (rather than
        // throwing) — that's the common "haven't logged in yet" path
        // and shouldn't read as an error.
        g.set("__cm_keychain_get", Function::new(ctx.clone(), |service: String, account: String| -> rquickjs::Result<Option<String>> {
            let entry = Entry::new(&service, &account).map_err(map)?;
            match entry.get_password() {
                Ok(s) => Ok(Some(s)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(map(e)),
            }
        })?)?;

        // Idempotent — deleting a missing entry is a no-op rather than
        // an error.
        g.set("__cm_keychain_delete", Function::new(ctx.clone(), |service: String, account: String| -> rquickjs::Result<()> {
            let entry = Entry::new(&service, &account).map_err(map)?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(map(e)),
            }
        })?)?;

        Ok(())
    })?;
    Ok(())
}

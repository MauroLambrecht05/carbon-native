//! Loads + validates carbon.toml. Mirrors `cli/src/config.ts`.

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::fs;
use std::path::Path;

use crate::paths::Backend;

#[derive(Debug, Clone)]
pub struct CarbonConfig {
    pub app_name: String,
    pub app_version: String,
    pub backend: Backend,
    pub bytecode: bool,
}

#[derive(Deserialize)]
struct RawConfig {
    app: RawApp,
    runtime: Option<RawRuntime>,
}

#[derive(Deserialize)]
struct RawApp {
    name: Option<String>,
    version: Option<String>,
}

#[derive(Deserialize)]
struct RawRuntime {
    backend: Option<String>,
    bytecode: Option<bool>,
}

pub fn load(project_dir: &Path) -> Result<CarbonConfig> {
    let path = project_dir.join("carbon.toml");
    if !path.exists() {
        bail!("carbon.toml not found in {}", project_dir.display());
    }
    let text = fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    let raw: RawConfig = toml::from_str(&text)
        .map_err(|e| anyhow!("carbon.toml parse error: {}", e))?;

    let name = raw.app.name.ok_or_else(|| anyhow!(
        r#"carbon.toml: [app] requires "name" and "version""#
    ))?;
    let version = raw.app.version.ok_or_else(|| anyhow!(
        r#"carbon.toml: [app] requires "name" and "version""#
    ))?;

    let backend_str = raw
        .runtime
        .as_ref()
        .and_then(|r| r.backend.clone())
        .unwrap_or_else(|| "webview2".to_string());
    let backend = Backend::from_str(&backend_str).ok_or_else(|| {
        anyhow!(
            r#"carbon.toml [runtime].backend = "{}" is not one of: webview2, mini, verso"#,
            backend_str
        )
    })?;
    let bytecode = raw
        .runtime
        .as_ref()
        .and_then(|r| r.bytecode)
        .unwrap_or(false);

    Ok(CarbonConfig {
        app_name: name,
        app_version: version,
        backend,
        bytecode,
    })
}

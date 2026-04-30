// Phase 1.5α: integration-test entry that pulls `src/material.rs` into a
// standalone crate via `#[path]`, so we can run `cargo test -p carbon-mini
// material::` *before* the integrator (1.5δ) wires `mod material;` into
// `main.rs`.
//
// This file is the only way to exercise material.rs's test suite from the
// carbon-mini crate today. Once 1.5δ adds `mod material;` to `main.rs`,
// this file becomes redundant — but harmless to keep.

#[path = "../src/material.rs"]
mod material;

// Re-export under the integration crate's `material::` path so
// `cargo test material::` picks up the inner `tests` module of
// material.rs (cargo runs `#[cfg(test)]` modules of every binary
// + every integration test).

#[test]
fn material_module_links() {
    // Trivial sanity check that the public API symbols resolve.
    let _ = material::SHADER_BASIC.len();
    let _ = material::SHADER_STANDARD.len();
    let _ = material::SHADER_PHONG.len();
    let m = material::Material::Basic {
        color: [1.0, 1.0, 1.0, 1.0],
        opacity: 1.0,
        side: material::Side::Front,
        map: None,
    };
    assert_eq!(m.uniform_size(), 32);
}

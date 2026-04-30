// build.rs — emit linker args so the carbon-mini executable EXPORTS the
// `carbon_js_*` host helpers as resolvable symbols. Plugin DLLs resolve them
// at runtime via GetProcAddress(GetModuleHandle(NULL), …) on Windows or
// dlsym(RTLD_DEFAULT, …) on POSIX (see packages/carbon-sdk/rust/src/ffi.rs
// for the resolver code).
//
// On Windows, executables don't normally export ANY symbols by default; the
// linker only exports what's listed in a `.def` file or via /EXPORT switches.
// We emit one `/EXPORT:<sym>` per host helper. The MSVC linker mangles names
// minimally for `extern "C" fn` (no leading underscore on x64), so we list
// them verbatim.
//
// On POSIX, executable symbols are visible to dlsym(RTLD_DEFAULT) only when
// the binary was linked with `-rdynamic` (gcc) / `-Wl,--export-dynamic` (ld).
// We emit that flag for non-Windows targets.
//
// After building, verify with:
//     dumpbin /EXPORTS target/release/carbon-mini.exe | findstr carbon_js
// (Linux/macOS):
//     nm -D target/release/carbon-mini | grep carbon_js

fn main() {
    // Re-run only when this file changes. Build script outputs depend solely
    // on compile-time target detection, not on any source file content.
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    const HOST_SYMS: &[&str] = &[
        "carbon_js_get_context",
        "carbon_js_set_global_string",
        "carbon_js_set_global_number",
        "carbon_js_set_global_function",
        "carbon_js_eval",
    ];

    if target_os == "windows" {
        // MSVC linker. /EXPORT: appends entries to the export table of the
        // resulting .exe. Plugins then look them up via GetProcAddress on
        // GetModuleHandle(NULL).
        for sym in HOST_SYMS {
            // -bins limits this to binary crates (not the library), which
            // is exactly what we want — the test crate doesn't need it.
            println!("cargo:rustc-link-arg-bins=/EXPORT:{sym}");
        }
    } else {
        // ELF / Mach-O: ask the linker to publish the dynamic symbol table
        // so dlsym(RTLD_DEFAULT, …) can find them. -rdynamic is the gcc
        // spelling; rustc forwards it to the underlying linker.
        println!("cargo:rustc-link-arg-bins=-rdynamic");
    }
}

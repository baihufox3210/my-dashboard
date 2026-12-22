//! Compiles the crates that run in the browser and packs them into this program, so that one
//! `cargo build` makes the whole site.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};
use wasm_bindgen_cli_support::Bindgen;

const APPS: [&str; 3] = ["site", "studio", "eggs"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    for name in APPS.iter().chain(&["core", "dom"]) {
        println!("cargo:rerun-if-changed=../{name}/src");
        println!("cargo:rerun-if-changed=../{name}/Cargo.toml");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let release = env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let profile = if release { "wasm" } else { "wasm-dev" };
    // Beside the directory of this build, because the outer cargo has that one locked.
    let target =
        out.ancestors().find(|path| path.ends_with("build")).and_then(|path| path.ancestors().nth(2)).unwrap_or(&out).join("wasm-build");
    compile(profile, &target);

    let mut list = String::from("pub static APPS: &[App] = &[\n");
    for name in APPS {
        let compiled = target.join("wasm32-unknown-unknown").join(profile).join(format!("baihu_{name}.wasm"));
        let files = bind(name, &compiled, release);
        list += &format!("App {{ name: {name:?}, files: [");
        for (file, bytes) in files {
            let path = out.join(&file);
            fs::write(&path, pack(&bytes, if release { 11 } else { 4 })).expect("OUT_DIR can be written to");
            list += &format!("({file:?}, include_bytes!({path:?})), ");
        }
        list += "] },\n";
    }
    list += "];\n";
    fs::write(out.join("apps.rs"), list).expect("OUT_DIR can be written to");
}

fn compile(profile: &str, target: &Path) {
    let mut cargo = Command::new(env::var_os("CARGO").expect("cargo sets CARGO"));
    cargo
        .args(["build", "--quiet", "--locked", "--target", "wasm32-unknown-unknown", "--profile", profile, "--target-dir"])
        .arg(target)
        .current_dir("../..");
    for name in APPS {
        cargo.args(["-p", &format!("baihu-{name}")]);
    }
    // Flags for the server, such as the ones for a static binary, mean nothing here.
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "CARGO_BUILD_TARGET",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_PROFILE_RELEASE_LTO",
    ] {
        cargo.env_remove(name);
    }
    let status = cargo.status().expect("cargo can be started");
    assert!(status.success(), "編譯瀏覽器端的程式失敗；若缺少目標平台，請執行 rustup target add wasm32-unknown-unknown");
}

/// The script that starts an app, and the app itself.
fn bind(name: &str, compiled: &Path, release: bool) -> [(String, Vec<u8>); 2] {
    let mut bindgen = Bindgen::new();
    bindgen
        .input_path(compiled)
        .typescript(false)
        .omit_default_module_path(true)
        .remove_name_section(release)
        .remove_producers_section(true);
    let mut output = bindgen.web(true).and_then(|bindgen| bindgen.generate_output()).expect("wasm-bindgen understands the compiled app");
    let wasm = output.wasm_mut().emit_wasm();
    let wasm_name = format!("{name}-{}.wasm", hash(&wasm));
    let script = format!("{}__wbg_init({{module_or_path:'/app/{wasm_name}'}});\n", tidy(output.js()));
    let script_name = format!("{name}-{}.js", hash(script.as_bytes()));
    [(script_name, script.into_bytes()), (wasm_name, wasm)]
}

/// Drops indentation and comments that fill whole lines.
fn tidy(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    for line in script.lines().map(str::trim) {
        if !(line.is_empty() || line.starts_with("//") || line.starts_with("/*") || line.starts_with("* ") || line == "*" || line == "*/") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn hash(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn pack(bytes: &[u8], quality: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let params = brotli::enc::BrotliEncoderParams { quality, size_hint: bytes.len(), ..Default::default() };
    brotli::BrotliCompress(&mut &bytes[..], &mut out, &params).expect("compressing in memory cannot fail");
    out
}

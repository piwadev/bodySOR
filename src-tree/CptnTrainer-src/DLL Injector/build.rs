// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.

fn visesor_meta() {
    let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let root_v = manifest.join("../../../VERSION");
    let vpath = if root_v.is_file() { root_v } else { manifest.join("../../VERSION") };
    println!("cargo:rerun-if-changed={}", vpath.display());
    let raw = std::fs::read_to_string(&vpath).unwrap_or_else(|_| "0.01".into());
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    println!("cargo:rustc-env=VISESOR_VERSION=v{trimmed}");
    let git_hash = std::process::Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .current_dir(manifest.join("../.."))
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".into());
    println!("cargo:rustc-env=VISESOR_BUILD_ID={git_hash}");
    // Empty by default — set BODYSOR_UPDATE_REPO=owner/repo at build time when hosting is ready.
    let repo = std::env::var("BODYSOR_UPDATE_REPO").unwrap_or_else(|_| "piwadev/bodySOR".into());
    println!("cargo:rustc-env=BODYSOR_UPDATE_REPO={repo}");
    println!("cargo:rerun-if-env-changed=BODYSOR_UPDATE_REPO");
    let changelog = manifest.join("../../CHANGELOG.md");
    println!("cargo:rerun-if-changed={}", changelog.display());
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let body = std::fs::read_to_string(&changelog).unwrap_or_else(|_| "# Changelog\n".into());
    std::fs::write(out.join("CHANGELOG.md"), body).expect("write changelog");
}

fn main() {
    visesor_meta();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if cfg!(unix) {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let res = out.join("app.res");
        let lib = out.join("app_res.lib");
        let rc = std::process::Command::new("llvm-rc")
            .args(["/FO", res.to_str().unwrap(), "app.rc"])
            .status();
        if let Ok(st) = rc && st.success() {
            let cvt = std::process::Command::new("llvm-cvtres")
                .args(["/MACHINE:X64", &format!("/OUT:{}", lib.display()), res.to_str().unwrap()])
                .status();
            if let Ok(st2) = cvt && st2.success() {
                println!("cargo:rustc-link-search=native={}", out.display());
                println!("cargo:rustc-link-lib=static=app_res");
                println!("cargo:rerun-if-changed=app.rc");
                println!("cargo:rerun-if-changed=src/icon.ico");
                return;
            }
        }
    }
    embed_resource::compile("app.rc", embed_resource::NONE)
        .manifest_required()
        .expect("the icon resource compiles into the exe");
}

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_apple_translation_bridge)");
    println!("cargo:rerun-if-changed=src/swift/translate_bridge.swift");
    println!("cargo:rerun-if-changed=src/swift/selection_popup.swift");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "macos" {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let lib_path = out_dir.join("libomni_translate_bridge.a");
    let swift_src = PathBuf::from("src/swift/translate_bridge.swift");
    let popup_src = PathBuf::from("src/swift/selection_popup.swift");

    let swiftc = Command::new("xcrun")
        .args(["--find", "swiftc"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "swiftc".to_string());

    let sdk_path = Command::new("xcrun")
        .args(["--show-sdk-path"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

    let mut cmd = Command::new(&swiftc);
    cmd.args([
        "-O",
        "-parse-as-library",
        "-emit-library",
        "-static",
        "-target",
        "arm64-apple-macos13.0",
    ]);
    if let Some(ref sdk) = sdk_path {
        cmd.arg("-sdk").arg(sdk);
    }
    cmd.arg(&swift_src).arg(&popup_src).arg("-o").arg(&lib_path);

    match cmd.output() {
        Ok(out) if out.status.success() => {
            println!("cargo:rustc-cfg=has_apple_translation_bridge");
            println!("cargo:rustc-link-search=native={}", out_dir.display());
            println!("cargo:rustc-link-search=native=/usr/lib/swift");
            if let Some(ref sdk) = sdk_path {
                println!("cargo:rustc-link-search=native={}/usr/lib/swift", sdk);
            }
            println!("cargo:rustc-link-lib=static=omni_translate_bridge");
            println!("cargo:rustc-link-lib=framework=NaturalLanguage");
            println!("cargo:rustc-link-lib=framework=Foundation");
            println!("cargo:rustc-link-lib=framework=AppKit");
            println!("cargo:rustc-link-lib=framework=ApplicationServices");
            println!("cargo:rustc-link-arg=-Wl,-weak_framework,Translation");
            println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
        }
        Ok(out) => {
            println!(
                "cargo:warning=Swift translation bridge skipped: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Err(err) => {
            println!("cargo:warning=Swift translation bridge compiler unavailable: {}", err);
        }
    }
}

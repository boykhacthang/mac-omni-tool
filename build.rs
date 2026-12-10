use std::path::PathBuf;

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" {
        // Weak-link Apple's Translation.framework (macOS 15+/26+) so older macOS versions still launch cleanly.
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,Translation");
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
    generate_embedded_locales();
}

fn generate_embedded_locales() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let locales_dir = manifest_dir.join("locales");
    println!("cargo:rerun-if-changed=locales");

    let mut files: Vec<(String, String)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&locales_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let (Some(fname), Some(stem)) = (
                    path.file_name().and_then(|s| s.to_str()),
                    path.file_stem().and_then(|s| s.to_str()),
                ) {
                    println!("cargo:rerun-if-changed=locales/{}", fname);
                    files.push((stem.to_string(), fname.to_string()));
                }
            }
        }
    }

    let priority = |code: &str| match code {
        "vi" => 0,
        "en" => 1,
        _ => 2,
    };
    files.sort_by(|a, b| priority(&a.0).cmp(&priority(&b.0)).then_with(|| a.0.cmp(&b.0)));

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut code = String::from("pub const EMBEDDED_LOCALE_JSONS: &[(&str, &str)] = &[\n");
    for (lang_code, fname) in files {
        code.push_str(&format!(
            "    ({lang_code:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/locales/{fname}\"))),\n",
        ));
    }
    code.push_str("];\n");
    std::fs::write(out_dir.join("generated_locales.rs"), code)
        .expect("Failed to write generated_locales.rs");
}

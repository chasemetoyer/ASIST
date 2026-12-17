//! Builds MROS's PDF text helper (R2.1b, `workers/pdftext/main.swift`) with Xcode's Swift
//! compiler, for `fulltext` to carry inside MROS's own binary. It uses Apple's PDFKit and no
//! third-party code. Without `xcrun swiftc`, MROS builds without it, and a paper's PDF is then
//! read as unavailable (said so), never through anything else.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=workers/pdftext/main.swift");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo's OUT_DIR")).join("mros-pdftext");
    let built = Command::new("xcrun").args(["swiftc", "-O", "-o"]).arg(&out).arg("workers/pdftext/main.swift").status().map(|s| s.success()).unwrap_or(false);
    if !built {
        println!("cargo:warning=MROS's PDF helper didn't build (xcrun swiftc is missing or failed): a paper's PDF will read as unavailable");
        std::fs::write(&out, b"").expect("an empty helper");
    }
}

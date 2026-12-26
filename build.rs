fn main() {
    #[cfg(feature = "tui")]
    terminal();
    #[cfg(feature = "on-device")]
    if std::env::var("TARGET").unwrap() == "aarch64-apple-darwin" {
        apple_model();
    }
}

#[cfg(feature = "on-device")]
fn apple_model() {
    use std::{env, process::Command};
    let dir = env::var("OUT_DIR").unwrap();
    let src = "src/author/discovery/Model.swift";
    println!("cargo:rerun-if-changed={src}");
    let result = Command::new("/usr/bin/xcrun")
        .args([
            "swiftc",
            "-target",
            "arm64-apple-macosx26.0",
            "-parse-as-library",
            "-emit-library",
            "-static",
            "-module-name",
            "SkillReviewer",
            src,
            "-o",
        ])
        .arg(format!("{dir}/libSkillReviewer.a"))
        .status()
        .expect("Install the macOS command line tools.");
    assert!(
        result.success(),
        "Build the on-device reviewer with a macOS 26 or newer SDK."
    );
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=SkillReviewer");
    println!("cargo:rustc-link-lib=framework=FoundationModels");
}

#[cfg(feature = "tui")]
fn terminal() {
    use sha2::{Digest, Sha256};
    use std::{env, fmt::Write, fs, path::PathBuf};

    println!("cargo:rerun-if-env-changed=OPENTUI_LIB_DIR");
    assert_eq!(
        env::var("TARGET").unwrap(),
        "aarch64-apple-darwin",
        "Only Apple Silicon has a qualified OpenTUI archive. Build without --features tui."
    );
    let dir = PathBuf::from(
        env::var_os("OPENTUI_LIB_DIR").expect("Set OPENTUI_LIB_DIR as described in docs/build.md"),
    );
    assert!(dir.is_absolute(), "Use an absolute OPENTUI_LIB_DIR");
    for (name, expected) in [
        (
            "opentui.h",
            "3a394e63d1dc6a8faa2a92f37c4075ab56ac1e8a04fbcbab7cd9e6f5c44569bc",
        ),
        (
            "libopentui.a",
            "4512e2a7f39d6f0420af753023ec574858050ef010e49d669b718db766723797",
        ),
    ] {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = fs::read(path).expect("Missing OpenTUI file. See docs/build.md");
        let mut actual = String::new();
        for byte in Sha256::digest(bytes) {
            write!(actual, "{byte:02x}").unwrap();
        }
        assert_eq!(
            actual, expected,
            "OpenTUI 0.9.19 checksum mismatch for {name}"
        );
    }
}

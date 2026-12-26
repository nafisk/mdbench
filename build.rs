#[cfg(not(feature = "tui"))]
fn main() {}

#[cfg(feature = "tui")]
fn main() {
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

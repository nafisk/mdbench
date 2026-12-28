# Building mdBench

Use stable Rust with Cargo and a system SQLite development library. For a first build, get the source and fetch the locked dependencies.

```sh
git clone https://github.com/nafisk/mdbench.git &&
  cd mdbench &&
  cargo fetch --locked
```

If you already have a checkout, run `cargo fetch --locked` from its root when dependencies are missing. Run the remaining commands there. Neither build script downloads native code.

## Headless CLI

```sh
cargo build --locked --offline --no-default-features
cargo tree --locked --offline --no-default-features
otool -L target/debug/mdbench
target/debug/mdbench --help
```

The default binary runs all scripted operations without a display. On Linux use `ldd` in place of `otool -L`. The dependency tree and linker output should both be free of OpenTUI.

## Optional terminal on Apple Silicon

This is a local source build for `aarch64-apple-darwin`. Other targets need their own reviewed pin and terminal tests. Cargo.lock pins [opentui](https://crates.io/crates/opentui/0.9.19) and [opentui-sys](https://crates.io/crates/opentui-sys/0.9.19) at 0.9.19 with crates.io checksums. Use the [matching upstream release](https://github.com/anomalyco/opentui/releases/tag/v0.9.19) following the [Rust installation guide](https://opentui.com/docs/bindings/rust/install/).

Run the following preparation step once from the repository root in a trusted checkout. It stops on an existing installation or a checksum error. Keep all extracted files together.

```sh
(
  set -eu
  mkdir -p target
  zip=target/opentui-native-v0.9.19-darwin-arm64.zip
  dir=target/opentui-0.9.19-darwin-arm64
  test ! -e "$dir"
  test ! -e "$zip"
  curl -fLsS --proto '=https' --proto-redir '=https' -o "$zip" \
    'https://github.com/anomalyco/opentui/releases/download/v0.9.19/opentui-native-v0.9.19-darwin-arm64.zip'
  echo "101f670350c17bce1d6c286feb1ea6cc3ca537527bb0673b08755f272bebdf7b  $zip" | shasum -a 256 -c -
  unzip -q "$zip" -d "$dir"
)
```

Set an absolute path in each build shell. The bindings link the static library. Before linking mdBench, build.rs verifies the exact SHA-256 of both the archive member `libopentui.a` and its `opentui.h`. The bindings also check the generated ABI against the header. Keep the directory private and unchanged during the build.

```sh
export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"
cargo build --locked --offline --features tui
cargo test --locked --offline --features tui --bin mdbench --test cli
python3 tests/terminal.py
python3 tests/opentui_build.py
```

Run `target/debug/mdbench` in a terminal. Use `NO_COLOR=1` for monochrome. Scripts, JSON and help stay outside the renderer. The terminal test drives the executable plus a test-only panic handler through a pseudoterminal. A forced kill cannot run terminal cleanup.

## Create tests with a signed-in CLI

The default build supports drafting and answering with Astra and Neon
through [existing Codex and Antigravity sign-ins](authoring-connection.md).
Enable `tui` for the model picker. Only the optional Apple adapter needs `on-device`.

## On-device skill review

On Apple Silicon with macOS 26 or later, a compatible Swift compiler and
the local Apple Intelligence model available, enable `on-device`. With the
OpenTUI directory set as above, build the combined app using this command.

```sh
cargo build --locked --offline --features tui,on-device
```

For a headless reviewer use `--features on-device` alone. The build uses
the system Swift compiler and FoundationModels framework. No additional
Rust dependency, downloaded model or network service is required. Rebuild
without `on-device` to remove the adapter. On other hosts the preview and
saved records remain readable and local model generation is unavailable.
See [skill review](cli.md#create-tests-from-a-skill) for controls and limits.

## Notices and removal

Keep the release's LICENSE, all LICENSE-* files, AUTHORS-LIBWEBP, PATENTS-LIBWEBP and FFMPEG-SOURCE.md with the native files. The Rust wrapper is MIT. The sys crate declares MIT AND LGPL-2.1-or-later. The native release includes FFmpeg, zlib, Yoga, Zig, LLVM, Ghostty and other components. mdBench does not use media playback. Before distributing any linked binary, review the upstream shipping instructions, include all applicable notices and provide the corresponding sources and relinking materials as required. This repository ships no native binaries.

To switch back, unset `OPENTUI_LIB_DIR` and rebuild with `--no-default-features`. Remove the downloaded ZIP and the matching extracted directory under `target/` to discard the local native kit. `cargo clean` also removes the build cache and the native kit in the default target directory. History and skills are independent of this directory.

## Choose a skill

First use opens New evaluation. With saved work, use the arrows and Enter to reopen a result locally or N for a new evaluation. On a saved scorecard, V opens the same picker for a new version of that run.

Enter on Skill edits the selected path. Type to replace it, or move the cursor to edit. Tab completes a literal path, arrows select a match and Enter captures the file. The default is `~/.agents/skills/`. An explicit `MDBENCH_INPUT_ROOT` confines both completion and selection and starts at `./`. Without that override, relative selections start in the current directory. The picker accepts explicit absolute locations and expands only a leading `~/`. The CLI keeps its existing input-root rules.

B opens Paste. Enter inserts a line. Tab moves to Use text, then to Toggle Vim. F2 toggles Vim directly. In normal mode use h, j, k and l to move, i to insert, a to append and x to delete. Esc leaves insertion before closing the editor. I inspects captured text. The picker keeps the pending edit in memory and never modifies the source. Selecting a file or accepting text cannot launch a run.

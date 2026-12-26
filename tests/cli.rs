use std::process::{Command, Output, Stdio};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mdbench"))
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn help_needs_no_terminal_or_home() {
    let result = run(&["--help"]);
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("mdbench [")
    );
}

#[test]
fn invalid_commands_only_write_diagnostics() {
    for args in [&["unknown"][..], &["--bad"], &["--help", "oops"], &[""]] {
        let result = run(args);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8(result.stderr).unwrap().contains("--help"));
    }
}

#[cfg(not(feature = "tui"))]
#[test]
fn interactive_requests_explain_how_to_get_the_renderer() {
    for args in [&[][..], &["SKILL.md"], &["./skills/pony"], &["src"]] {
        let result = run(args);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert!(
            String::from_utf8(result.stderr)
                .unwrap()
                .contains("--features tui")
        );
    }
}

use std::{
    io::Write,
    process::{Command, Stdio},
};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_terahid-cli"))
}

#[test]
fn defaults_command_works_without_user_home() {
    let output = cli()
        .env_remove("HOME")
        .env_remove("USERPROFILE")
        .arg("defaults")
        .output()
        .expect("CLI 起動");
    assert!(output.status.success());
    let config = String::from_utf8(output.stdout).expect("TOML");
    assert!(config.contains("[rules.launcher]") && config.contains("cmd"));
    assert!(terahid_core::Config::parse(&config).is_ok());
}

#[test]
fn simulate_from_stdin_reports_each_outcome_without_os_input() {
    let mut child = cli()
        .args(["simulate", "-"])
        .env_remove("HOME")
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("CLI 起動");
    child
        .stdin
        .take()
        .expect("標準入力")
        .write_all(
            br#"
        [[events]]
        trigger = {kind="hotkey", key="space"}
        modifiers = ["cmd"]
        [[events]]
        trigger = {kind="hotkey", key="space"}
        [[events]]
        trigger = {kind="hotkey", key="space"}
        origin = "emitted"
        modifiers = ["cmd"]
    "#,
        )
        .expect("入力列の書き込み");
    let output = child.wait_with_output().expect("CLI 終了");
    assert!(output.status.success());
    let output = String::from_utf8(output.stdout).expect("出力");
    assert_eq!(
        output,
        "1\tapply\t{ kind = \"launcher\" }\n2\tpass-through\n3\tpass-through\n"
    );
}

#[test]
fn check_rejects_an_explicit_missing_file() {
    let output = cli()
        .args(["--config", "does-not-exist-fake-config.toml", "check"])
        .output()
        .expect("CLI 起動");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("does-not-exist-fake-config.toml"));
}

#[test]
fn version_is_the_workspace_version() {
    let output = cli().arg("--version").output().expect("CLI 起動");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("terahid-cli v{}\n", env!("CARGO_PKG_VERSION"))
    );
}
#[test]
fn public_examples_run_end_to_end() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let output = cli()
        .arg("--config")
        .arg(examples.join("config.toml"))
        .arg("simulate")
        .arg(examples.join("events.toml"))
        .output()
        .expect("CLI 起動");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("出力");
    let lines = stdout.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 7);
    for (line, expected) in lines.iter().zip([
        "launcher",
        "send-key",
        "close-tabs-right",
        "f9",
        "pass-through",
        "remap-key",
        "pass-through",
    ]) {
        assert!(line.contains(expected), "{line}: {expected}");
    }
}

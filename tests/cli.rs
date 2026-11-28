use std::process::Command;

#[test]
fn help_displays_usage_and_succeeds() {
    let output = Command::new(env!("CARGO_BIN_EXE_freqveil"))
        .arg("--help")
        .output()
        .expect("the freqveil binary should run");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Usage: freqveil"));
    assert!(stdout.contains("--version"));
}

#[test]
fn version_displays_package_name_and_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_freqveil"))
        .arg("--version")
        .output()
        .expect("the freqveil binary should run");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("freqveil "));
    assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
}

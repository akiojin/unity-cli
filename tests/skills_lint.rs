#[test]
fn severity_controls_diagnostics_and_exit_code() {
    let root = tempfile::tempdir().unwrap();
    let skill = root.path().join("unity-invalid");
    std::fs::create_dir(&skill).unwrap();
    std::fs::write(skill.join("SKILL.md"), "---\nname: unity-invalid\n---\n").unwrap();

    for (severity, code) in [("warning", 0), ("error", 1)] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_unity-cli"))
            .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
            .args(["skills", "lint", "--severity", severity, "--root"])
            .arg(root.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains(&format!("{severity} [R01]")), "{stdout}");
    }
}

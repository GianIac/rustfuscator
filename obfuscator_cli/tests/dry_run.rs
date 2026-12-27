use std::{fs, process::Command};

#[test]
fn json_dry_run_previews_changes_without_creating_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join(".obfuscate.toml"),
        "[obfuscation]\nstrings = true\ncontrol_flow = false\n",
    )
    .unwrap();
    let source = "fn main() { let message: &str = \"hello\"; }";
    fs::write(root.join("input.rs"), source).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_obfuscator_cli"))
        .current_dir(root)
        .args([
            "-i",
            "input.rs",
            "-o",
            "out",
            "--json",
            "--dry-run",
            "--diff",
        ])
        .output()
        .unwrap();

    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("obfuscate_str!(\"hello\")"));
    assert!(!root.join("obf_json").exists());
    assert!(!root.join("out").exists());
    assert_eq!(fs::read_to_string(root.join("input.rs")).unwrap(), source);
}

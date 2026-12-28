use anyhow::{bail, Context, Result};
use similar::TextDiff;
use std::fs;
use std::path::Path;
use toml_edit::{value, DocumentMut, Item, Table};
use walkdir::WalkDir;

use crate::config::ObfuscateConfig;
use crate::file_filter::filter_rust_files;
use crate::file_io::{collect_rust_files, format_rust_file, write_transformed};
use crate::processor::process_file;

pub fn process_project(
    input: &Path,
    output: &Path,
    format: bool,
    config: &ObfuscateConfig,
    dry_run: bool,
    diff_ctx: Option<usize>,
    verbose: bool,
) -> Result<()> {
    if dry_run {
        println!("Dry run: scanning project without copying...");
        transform_rust_files(input, config, true, diff_ctx, verbose)?;
        return Ok(());
    }

    ensure_output_outside_input(input, output)?;
    copy_full_structure(input, output)?;
    transform_rust_files(output, config, false, diff_ctx, verbose)?;
    patch_cargo_toml(output)?;

    if format {
        format_rust_files(output)?;
    }

    Ok(())
}

fn ensure_output_outside_input(input: &Path, output: &Path) -> Result<()> {
    let input = input
        .canonicalize()
        .with_context(|| format!("Cannot resolve input path {}", input.display()))?;
    let output = if output.exists() {
        output
            .canonicalize()
            .with_context(|| format!("Cannot resolve output path {}", output.display()))?
    } else {
        let parent = output
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let parent = parent
            .canonicalize()
            .with_context(|| format!("Cannot resolve output parent {}", parent.display()))?;
        parent.join(
            output
                .file_name()
                .context("Output path must have a final component")?,
        )
    };

    if output.starts_with(&input) {
        bail!(
            "Output directory '{}' must be outside input project '{}'",
            output.display(),
            input.display()
        );
    }
    if input.starts_with(&output) {
        bail!("Output directory must not contain the input project");
    }
    Ok(())
}

fn project_entries(root: &Path) -> impl Iterator<Item = Result<walkdir::DirEntry, walkdir::Error>> {
    WalkDir::new(root).into_iter().filter_entry(|entry| {
        entry.depth() == 0
            || (entry.file_name() != ".git"
                && !(entry.file_name() == "target" && entry.file_type().is_dir()))
    })
}

fn copy_full_structure(input: &Path, output: &Path) -> Result<()> {
    if !input.is_dir() {
        bail!("Expected a project directory: {}", input.display());
    }
    for entry in project_entries(input) {
        let entry = entry?;
        let source = entry.path();
        let dest = output.join(source.strip_prefix(input)?);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&dest)?;
        } else {
            fs::copy(source, &dest).with_context(|| {
                format!("Error copying {} to {}", source.display(), dest.display())
            })?;
        }
    }
    Ok(())
}

fn transform_rust_files(
    project_root: &Path,
    config: &ObfuscateConfig,
    dry_run: bool,
    diff_ctx: Option<usize>,
    verbose: bool,
) -> Result<()> {
    let files = collect_rust_files(project_entries(project_root))?;
    let files = filter_rust_files(files, project_root, config)?;
    println!(
        "Found {} Rust files ({} selected, {} skipped)",
        files.selected.len() + files.skipped.len(),
        files.selected.len(),
        files.skipped.len()
    );
    if verbose {
        for skipped in &files.skipped {
            println!(
                "• [SKIP] {} ({})",
                skipped.relative_path.display(),
                skipped.reason
            );
        }
    }

    for file in files.selected {
        let file_path = file.path;
        let relative = file.relative_path;
        let (transformed, changed, before_opt) =
            process_file(&file_path, &relative, config, false)?;

        if verbose {
            println!(
                "• {} {}",
                if changed { "[CHANGED]" } else { "[UNCHANGED]" },
                relative.display()
            );
        }

        if changed {
            if let Some(ctx) = diff_ctx {
                if let Some(before) = before_opt.as_ref() {
                    let diff = TextDiff::from_lines(before, &transformed);
                    let old = format!("{} (before)", relative.display());
                    let new = format!("{} (after)", relative.display());
                    println!(
                        "{}",
                        diff.unified_diff().context_radius(ctx).header(&old, &new)
                    );
                }
            }
            if !dry_run {
                println!("Writing {}", file_path.display());
                write_transformed(&file_path, &transformed, false)?;
            }
        }
    }
    Ok(())
}

fn patch_cargo_toml(project_root: &Path) -> Result<()> {
    for entry in project_entries(project_root) {
        let entry = entry?;
        if entry.file_name() != "Cargo.toml" {
            continue;
        }
        let cargo_path = entry.path();

        let content = fs::read_to_string(cargo_path)?;
        let mut doc = content.parse::<DocumentMut>()?;

        // Skip virtual manifests
        if !doc.contains_key("package") {
            println!(
                "Skipping patch: {} is a virtual manifest",
                cargo_path.display()
            );
            continue;
        }

        if doc.get("dependencies").is_none() {
            doc["dependencies"] = Item::Table(Table::new());
        }

        let deps = doc["dependencies"]
            .as_table_mut()
            .context("Expected [dependencies] to be a table")?;

        // Only insert if not already present
        if !deps.contains_key("rust_code_obfuscator") {
            deps.insert("rust_code_obfuscator", value(env!("CARGO_PKG_VERSION")));
        }

        fs::write(cargo_path, doc.to_string())?;
        println!("✓ Patched dependencies in {}", cargo_path.display());
    }

    Ok(())
}

fn format_rust_files(project_root: &Path) -> Result<()> {
    for path in collect_rust_files(project_entries(project_root))? {
        format_rust_file(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn try_format_rust_files() {
        let src: &str = r#"pub const TEST:    &str =     "test";"#;

        let file_name = "simple_file.rs";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file_name);
        std::fs::write(&path, src).unwrap();

        format_rust_files(dir.path()).unwrap();

        let formated_content = fs::read_to_string(path).unwrap();
        assert_eq!(formated_content.trim(), r#"pub const TEST: &str = "test";"#);
    }

    #[test]
    fn rejects_project_output_inside_input_tree() {
        let input = tempfile::tempdir().unwrap();
        let output = input.path().join("obfuscated");

        let error = ensure_output_outside_input(input.path(), &output).unwrap_err();
        assert!(error.to_string().contains("must be outside input project"));
    }

    #[test]
    fn rejects_project_output_containing_input() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input");
        fs::create_dir(&input).unwrap();
        assert!(ensure_output_outside_input(&input, root.path()).is_err());
    }

    #[test]
    fn accepts_sibling_project_output() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input");
        fs::create_dir(&input).unwrap();

        ensure_output_outside_input(&input, &root.path().join("output")).unwrap();
    }

    #[test]
    fn rejects_existing_output_equal_to_input() {
        let input = tempfile::tempdir().unwrap();

        let error = ensure_output_outside_input(input.path(), input.path()).unwrap_err();
        assert!(error.to_string().contains("must be outside input project"));
    }

    #[test]
    fn patches_package_manifests_but_skips_virtual_manifests() {
        let root = tempfile::tempdir().unwrap();
        let member = root.path().join("member");
        fs::create_dir(&member).unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[workspace]\nmembers = [\"member\"]\n",
        )
        .unwrap();
        fs::write(
            member.join("Cargo.toml"),
            "[package]\nname = \"member\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        patch_cargo_toml(root.path()).unwrap();

        let workspace = fs::read_to_string(root.path().join("Cargo.toml")).unwrap();
        let package = fs::read_to_string(member.join("Cargo.toml")).unwrap();
        assert!(!workspace.contains("rust_code_obfuscator"));
        let manifest = package.parse::<DocumentMut>().unwrap();
        assert_eq!(
            manifest["dependencies"]["rust_code_obfuscator"].as_str(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert!(!package.contains("cryptify"));
    }

    #[test]
    fn preserves_existing_rustfuscator_dependency() {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\nrust_code_obfuscator = \"0.2\"\n",
        )
        .unwrap();

        patch_cargo_toml(root.path()).unwrap();

        let package = fs::read_to_string(root.path().join("Cargo.toml")).unwrap();
        assert!(package.contains("rust_code_obfuscator = \"0.2\""));
    }

    #[test]
    fn skips_git_and_build_artifacts_at_any_depth() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input");
        let output = root.path().join("output");
        for excluded in [".git", "target", "member/target"] {
            let dir = input.join(excluded);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("invalid.rs"), "not Rust").unwrap();
        }
        fs::write(input.join("member/.git"), "gitdir: elsewhere").unwrap();
        fs::write(input.join("member/target.rs"), "fn demo() {}").unwrap();
        fs::create_dir_all(output.join("target")).unwrap();
        fs::write(output.join("target/Cargo.toml"), "invalid manifest").unwrap();

        assert_eq!(
            collect_rust_files(project_entries(&input)).unwrap(),
            [input.join("member/target.rs")]
        );
        copy_full_structure(&input, &output).unwrap();
        patch_cargo_toml(&output).unwrap();
        assert!(!output.join(".git").exists());
        assert!(!output.join("target/invalid.rs").exists());
        assert!(!output.join("member/target").exists());
        assert!(!output.join("member/.git").exists());
        assert!(output.join("member/target.rs").is_file());
    }

    #[test]
    fn copies_nested_project_structure() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input");
        let output = root.path().join("output");
        fs::create_dir_all(input.join("src/nested")).unwrap();
        fs::write(input.join("src/nested/lib.rs"), "pub fn demo() {}\n").unwrap();

        copy_full_structure(&input, &output).unwrap();

        assert_eq!(
            fs::read_to_string(output.join("src/nested/lib.rs")).unwrap(),
            "pub fn demo() {}\n"
        );

        fs::write(input.join("src/nested/lib.rs"), "pub fn updated() {}\n").unwrap();
        copy_full_structure(&input, &output).unwrap();
        assert_eq!(
            fs::read_to_string(output.join("src/nested/lib.rs")).unwrap(),
            "pub fn updated() {}\n"
        );
        assert!(!output.join("input").exists());
    }

    #[test]
    fn project_mode_copies_transforms_and_patches_a_complete_project() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input");
        let output = root.path().join("output");
        fs::create_dir_all(input.join("src")).unwrap();
        fs::write(
            input.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(
            input.join("src/lib.rs"),
            "pub fn secret() { let value: &str = \"hidden\"; }\n",
        )
        .unwrap();
        let config = ObfuscateConfig {
            obfuscation: crate::config::ObfuscationSection {
                strings: true,
                min_string_length: None,
                ignore_strings: None,
                control_flow: false,
                control_flow_files: None,
                dummy_branches: None,
                obfuscate_logging: None,
                skip_files: None,
                skip_attributes: None,
            },
            identifiers: None,
            include: None,
            logging_macros: None,
        };

        process_project(&input, &output, true, &config, false, Some(1), true).unwrap();

        let source = fs::read_to_string(output.join("src/lib.rs")).unwrap();
        assert!(source.contains("obfuscate_str!(\"hidden\")"), "{source}");

        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let patch = format!(
            "patch.crates-io.rust_code_obfuscator.path={}",
            value(workspace.to_str().unwrap())
        );
        let build = std::process::Command::new(env!("CARGO"))
            .current_dir(&output)
            .args(["build", "--offline", "--config", &patch])
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "Generated project failed to build:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
    }

    #[test]
    fn dry_run() {
        let src: &str = r#"pub const TEST: &str = "test";"#;

        let file_name = "simple_file.rs";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file_name);
        std::fs::write(&path, src).unwrap();

        let config = ObfuscateConfig {
            obfuscation: crate::config::ObfuscationSection {
                strings: true,
                min_string_length: None,
                ignore_strings: None,
                control_flow: true,
                control_flow_files: None,
                dummy_branches: None,
                obfuscate_logging: None,
                skip_files: None,
                skip_attributes: None,
            },
            identifiers: None,
            include: None,
            logging_macros: None,
        };

        let result = transform_rust_files(&path, &config, true, None, false);
        match result {
            Ok(_) => {}
            Err(_) => panic!("transform_rust_files fails with error"),
        }
        let formated_content = fs::read_to_string(path).unwrap();
        assert_eq!(formated_content.trim(), src);
    }

    #[test]
    fn try_transform_rust_files_with_no_format() {
        let src_1: &str = r#"
fn main() {let test: &str = "test";}
"#;
        let src_2: &str = r#"
fn main() {let test: &str = "test";loop {}}
"#;
        let src_3: &str = r#"
fn main() {
while true {}
for i in [] {}
let x = Some(1);
match x {
    None => None,
    Some(i) => {},
    _ => {},}}
"#;

        let file_name_1 = "simple_file_1.rs";
        let file_name_2 = "simple_file_2.rs";
        let file_name_3 = "simple_file_3.rs";
        let dir = tempfile::tempdir().unwrap();
        let path_1 = dir.path().join(file_name_1);
        let path_2 = dir.path().join(file_name_2);
        let path_3 = dir.path().join(file_name_3);
        std::fs::write(&path_1, src_1).unwrap();
        std::fs::write(&path_2, src_2).unwrap();
        std::fs::write(&path_3, src_3).unwrap();

        let config = ObfuscateConfig {
            obfuscation: crate::config::ObfuscationSection {
                strings: true,
                min_string_length: None,
                ignore_strings: None,
                control_flow: true,
                control_flow_files: None,
                dummy_branches: None,
                obfuscate_logging: None,
                skip_files: None,
                skip_attributes: None,
            },
            identifiers: None,
            include: None,
            logging_macros: None,
        };

        let result = transform_rust_files(dir.path(), &config, false, None, false);
        match result {
            Ok(_) => {}
            Err(_) => panic!("transform_rust_files fails with error"),
        }
        let formated_content = fs::read_to_string(path_1).unwrap();
        for line in formated_content.lines() {
            println!("{}", line);
        }
        let formated_content = fs::read_to_string(path_2).unwrap();
        for line in formated_content.lines() {
            println!("{}", line);
        }
        let formated_content = fs::read_to_string(path_3).unwrap();
        for line in formated_content.lines() {
            println!("{}", line);
        }
    }
}

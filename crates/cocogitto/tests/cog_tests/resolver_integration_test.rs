use cocogitto_test_helpers::*;

use assert_cmd::Command;
use cmd_lib::run_cmd;
use sealed_test::prelude::*;
use speculoos::prelude::*;
use std::fs;

#[sealed_test]
fn test_resolver_based_bump_order() -> anyhow::Result<()> {
    // Arrange
    git_init()?;

    run_cmd! {
        mkdir packages;
        mkdir packages/package-a;
        mkdir packages/package-b;
        mkdir packages/package-c;
        echo "content a" > packages/package-a/file.txt;
        echo "content b" > packages/package-b/file.txt;
        echo "content c" > packages/package-c/file.txt;
    }?;

    fs::write(
        "Cargo.toml",
        r#"
[workspace]
members = [
    "packages/package-a",
    "packages/package-b",
    "packages/package-c"
]
"#,
    )?;

    fs::write(
        "packages/package-a/Cargo.toml",
        r#"
[package]
name = "package-a"
version = "0.1.0"
edition = "2021"

[lib]
name = "package_a"
path = "src/lib.rs"

[dependencies]
package-b = { path = "../package-b" }
"#,
    )?;

    fs::write(
        "packages/package-b/Cargo.toml",
        r#"
[package]
name = "package-b"
version = "0.1.0"
edition = "2021"

[lib]
name = "package_b"
path = "src/lib.rs"

[dependencies]
package-c = { path = "../package-c" }
"#,
    )?;

    fs::write(
        "packages/package-c/Cargo.toml",
        r#"
[package]
name = "package-c"
version = "0.1.0"
edition = "2021"

[lib]
name = "package_c"
path = "src/lib.rs"
"#,
    )?;

    fs::create_dir_all("packages/package-a/src")?;
    fs::create_dir_all("packages/package-b/src")?;
    fs::create_dir_all("packages/package-c/src")?;
    fs::write("packages/package-a/src/lib.rs", "// dummy lib")?;
    fs::write("packages/package-b/src/lib.rs", "// dummy lib")?;
    fs::write("packages/package-c/src/lib.rs", "// dummy lib")?;

    let config = r#"
[monorepo]
resolver = "Cargo"

[monorepo.packages.package-a]
path = "packages/package-a"

[monorepo.packages.package-b]
path = "packages/package-b"

[monorepo.packages.package-c]
path = "packages/package-c"
"#;

    fs::write("cog.toml", config)?;

    // Commit initial setup
    run_cmd!(git add .; git commit -m "chore: initial setup")?;

    // Make changes to packages in reverse dependency order (c depends on b depends on a)
    fs::write("packages/package-c/new_file.txt", "new content c")?;
    run_cmd!(git add .; git commit -m "feat: add feature to package-c")?;

    fs::write("packages/package-b/new_file.txt", "new content b")?;
    run_cmd!(git add .; git commit -m "feat: add feature to package-b")?;

    fs::write("packages/package-a/new_file.txt", "new content a")?;
    run_cmd!(git add .; git commit -m "feat: add feature to package-a")?;

    // Act
    let output = Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--auto", "--dry-run"])
        .output()?;

    let stdout = String::from_utf8(output.stdout)?;

    // Assert
    assert_that!(stdout).is_equal_to(
        r#"package-c-0.1.0
package-b-0.1.0
package-a-0.1.0
0.1.0
"#
        .to_string(),
    );

    Ok(())
}

#[sealed_test]
fn npm_resolver_reads_package_json_beside_cargo_toml() -> anyhow::Result<()> {
    // Arrange
    git_init()?;
    fs::create_dir_all("packages/a")?;
    fs::create_dir_all("packages/b")?;
    fs::write("Cargo.toml", "[workspace]\nmembers = []\n")?;
    fs::write(
        "package.json",
        r#"{ "workspaces": ["packages/a", "packages/b"] }"#,
    )?;
    fs::write(
        "packages/a/package.json",
        r#"{ "name": "a", "dependencies": { "b": "*" } }"#,
    )?;
    fs::write("packages/b/package.json", r#"{ "name": "b" }"#)?;
    fs::write(
        "cog.toml",
        r#"
[monorepo]
resolver = "Npm"

[monorepo.packages]
a = { path = "packages/a" }
b = { path = "packages/b" }
"#,
    )?;
    run_cmd!(git add .; git commit -q -m "feat: initial setup")?;

    // Act
    let output = Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--auto", "--dry-run"])
        .output()?;

    // Assert
    assert_that!(String::from_utf8(output.stdout)?)
        .is_equal_to("b-0.1.0\na-0.1.0\n0.1.0\n".to_string());
    Ok(())
}

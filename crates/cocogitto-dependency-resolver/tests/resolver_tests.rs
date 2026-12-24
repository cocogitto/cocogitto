use std::fs;
use std::path::PathBuf;

use cocogitto_dependency_resolver::DepGraphResolver;
use speculoos::prelude::*;

#[test]
fn cocogitto_workspace() -> anyhow::Result<()> {
    let resolver = DepGraphResolver::Cargo;
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR")?;
    let cargo_manifest = PathBuf::from(crate_dir).join("Cargo.toml");
    let dependencies = resolver.topological_sort(cargo_manifest)?;
    let dependencies: Vec<_> = dependencies.iter().map(String::as_str).collect();

    assert_that!(dependencies).is_equal_to(vec![
        "cocogitto-test-helpers",
        "cocogitto-settings",
        "cocogitto-dependency-resolver",
        "cocogitto",
    ]);

    Ok(())
}

// ┌───────────┐     ┌───────────┐
// │ package-b │ ◀── │ package-a │
// └───────────┘     └───────────┘
// │
// │
// ▼
// ┌───────────┐
// │ package-c │ ─┐
// └───────────┘  │
// │              │
// │              │
// ▼              │
// ┌───────────┐  │
// │ package-d │  │
// └───────────┘  │
// │              │
// │              │
// ▼              │
// ┌───────────┐  │
// │ package-e │ ◀┘
// └───────────┘

#[test]
fn cargo_workspace() -> anyhow::Result<()> {
    let resolver = DepGraphResolver::Cargo;
    let dependencies = resolver.topological_sort("tests/lang/cargo_workspace/Cargo.toml")?;
    let dependencies: Vec<_> = dependencies.iter().map(String::as_str).collect();

    assert_that!(dependencies).is_equal_to(vec![
        "package-e",
        "package-d",
        "package-c",
        "package-b",
        "package-a",
    ]);

    Ok(())
}

#[test]
fn mvn_workspace() -> anyhow::Result<()> {
    let resolver = DepGraphResolver::Maven;
    let dependencies = resolver.topological_sort("tests/lang/maven_modules/pom.xml")?;
    let dependencies: Vec<_> = dependencies.iter().map(String::as_str).collect();

    assert_that!(dependencies).is_equal_to(vec![
        "package-e",
        "package-d",
        "package-c",
        "package-b",
        "package-a",
    ]);

    Ok(())
}

#[test]
fn npm_workspace() -> anyhow::Result<()> {
    let resolver = DepGraphResolver::Npm;
    let dependencies = resolver.topological_sort("tests/lang/npm_workspace/package.json")?;
    let dependencies: Vec<_> = dependencies.iter().map(String::as_str).collect();

    assert_that!(dependencies).is_equal_to(vec![
        "package-e",
        "package-d",
        "package-c",
        "package-b",
        "package-a",
    ]);

    Ok(())
}

#[test]
fn npm_yarn_workspaces_object() -> anyhow::Result<()> {
    // Arrange
    let workspace = npm_fixture("yarn_object", &["a", "b"])?;
    fs::write(
        workspace.join("package.json"),
        r#"{ "workspaces": { "packages": ["a", "b"], "nohoist": ["**/x"] } }"#,
    )?;
    fs::write(
        workspace.join("a/package.json"),
        r#"{ "name": "a", "dependencies": { "b": "*" } }"#,
    )?;
    fs::write(workspace.join("b/package.json"), r#"{ "name": "b" }"#)?;

    // Act
    let dependencies = DepGraphResolver::Npm.topological_sort(workspace.join("package.json"))?;

    // Assert
    assert_that!(dependencies).is_equal_to(vec!["b".to_string(), "a".to_string()]);
    Ok(())
}

#[test]
fn npm_glob_workspaces() -> anyhow::Result<()> {
    // Arrange
    let workspace = npm_fixture(
        "glob",
        &[
            "packages/a",
            "packages/b",
            "packages/c",
            "packages/docs",
            "packages/excluded",
            "packages/a/node_modules/dep",
            "libs/nested/d",
        ],
    )?;
    fs::write(
        workspace.join("package.json"),
        r#"{ "workspaces": ["./packages/*", "!packages/excluded", "libs/**"] }"#,
    )?;
    fs::write(
        workspace.join("packages/a/package.json"),
        r#"{ "name": "a", "dependencies": { "b": "*" } }"#,
    )?;
    fs::write(
        workspace.join("packages/b/package.json"),
        r#"{ "name": "b", "dependencies": { "c": "*" } }"#,
    )?;
    fs::write(
        workspace.join("packages/c/package.json"),
        r#"{ "name": "c", "devDependencies": { "d": "*" } }"#,
    )?;
    fs::write(
        workspace.join("libs/nested/d/package.json"),
        r#"{ "name": "d" }"#,
    )?;
    fs::write(workspace.join("packages/excluded/package.json"), "{ broken")?;
    fs::write(
        workspace.join("packages/a/node_modules/dep/package.json"),
        "{ broken",
    )?;

    // Act
    let dependencies = DepGraphResolver::Npm.topological_sort(workspace.join("package.json"))?;

    // Assert
    assert_that!(dependencies).is_equal_to(["d", "c", "b", "a"].map(String::from).to_vec());
    Ok(())
}

#[test]
fn npm_invalid_member_manifest_is_an_error() -> anyhow::Result<()> {
    // Arrange
    let workspace = npm_fixture("invalid_member", &["a"])?;
    fs::write(workspace.join("a/package.json"), "{ broken")?;

    // Act
    let dependencies = DepGraphResolver::Npm.topological_sort(workspace.join("package.json"));

    // Assert
    let error = dependencies.unwrap_err().to_string();
    assert_that!(error.as_str()).contains("failed to parse");
    Ok(())
}

#[test]
fn npm_dependency_cycle_keeps_the_other_packages_ordered() -> anyhow::Result<()> {
    // Arrange: a -> b <-> c -> d
    let workspace = npm_fixture("cycle", &["a", "b", "c", "d"])?;
    for (name, manifest) in [
        ("a", r#"{ "name": "a", "dependencies": { "b": "*" } }"#),
        ("b", r#"{ "name": "b", "dependencies": { "c": "*" } }"#),
        (
            "c",
            r#"{ "name": "c", "dependencies": { "d": "*" }, "devDependencies": { "b": "*" } }"#,
        ),
        ("d", r#"{ "name": "d" }"#),
    ] {
        fs::write(workspace.join(name).join("package.json"), manifest)?;
    }

    // Act
    let dependencies = DepGraphResolver::Npm.topological_sort(workspace.join("package.json"))?;

    // Assert
    assert_that!(dependencies).is_equal_to(["d", "c", "b", "a"].map(String::from).to_vec());
    Ok(())
}

/// Create an empty directory per test, with a root manifest listing `members`
fn npm_fixture(name: &str, members: &[&str]) -> anyhow::Result<PathBuf> {
    let workspace = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&workspace);
    for member in members {
        fs::create_dir_all(workspace.join(member))?;
    }
    let root = format!(r#"{{ "workspaces": {members:?} }}"#);
    fs::write(workspace.join("package.json"), root)?;
    Ok(workspace)
}

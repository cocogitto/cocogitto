use std::fs;
use std::path::Path;
use std::process::Command;

use cocogitto_test_helpers::*;

use anyhow::Result;
use assert_cmd::prelude::*;
use predicates::prelude::*;
use sealed_test::prelude::*;
use speculoos::prelude::*;

#[sealed_test]
fn unknown_config_field_fails_with_suggestion() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("cog.toml", r#"descripton_case = "lowercase""#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("feat: Add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid config file `cog.toml`"))
        .stderr(predicate::str::contains("unknown field `descripton_case`"))
        .stderr(predicate::str::contains("Did you mean `description_case`?"));
    Ok(())
}

#[sealed_test]
fn invalid_config_value_fails() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("cog.toml", r#"description_case = "lowercse""#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("feat: Add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid config file `cog.toml`"))
        .stderr(predicate::str::contains("lowercse"));
    Ok(())
}

#[sealed_test]
fn malformed_config_toml_fails() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("cog.toml", "scopes = [\"api\"")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid config file `cog.toml`"));
    Ok(())
}

#[sealed_test]
fn invalid_config_does_not_fall_back_to_defaults_in_check() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    fs::write("cog.toml", "scopes = \"api\"")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid config file `cog.toml`"))
        .stderr(predicate::str::contains("No errored commits").not());
    Ok(())
}

#[sealed_test]
fn dot_config_file_is_used_when_no_root_config() -> Result<()> {
    // Arrange
    git_init()?;
    fs::create_dir(".config")?;
    fs::write(".config/cog.toml", r#"scopes = ["api"]"#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("feat(web): add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Allowed scopes: api"));
    Ok(())
}

#[sealed_test]
fn root_config_takes_precedence_over_dot_config() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("cog.toml", r#"scopes = ["root"]"#)?;
    fs::create_dir(".config")?;
    fs::write(".config/cog.toml", r#"scopes = ["dot"]"#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("feat(dot): add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Allowed scopes: root"));
    Ok(())
}

#[sealed_test]
fn invalid_dot_config_names_its_path() -> Result<()> {
    // Arrange
    git_init()?;
    fs::create_dir(".config")?;
    fs::write(".config/cog.toml", r#"description_case = "lowercse""#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("feat: add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Invalid config file `.config/cog.toml`",
        ));
    Ok(())
}

#[sealed_test]
fn explicit_config_path_overrides_default_locations() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("cog.toml", r#"scopes = ["root"]"#)?;
    fs::write("custom.toml", r#"scopes = ["custom"]"#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("--config")
        .arg("custom.toml")
        .arg("verify")
        .arg("feat(root): add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Allowed scopes: custom"));
    Ok(())
}

#[sealed_test]
fn init_does_nothing_when_dot_config_exists() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    fs::create_dir(".config")?;
    fs::write(".config/cog.toml", "")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("init")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Nothing to do"));
    assert_that!(Path::new("cog.toml")).does_not_exist();
    Ok(())
}

#[sealed_test]
fn unknown_commit_type_option_fails_with_suggestion() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = indoc::indoc!(
        r#"
        [commit_types]
        hotfix = { changelog_titel = "Hotfixes" }
        "#
    );
    fs::write("cog.toml", settings)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("hotfix: patch login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Invalid config file `cog.toml`"))
        .stderr(predicate::str::contains("unknown field `changelog_titel`"))
        .stderr(predicate::str::contains("Did you mean `changelog_title`?"));
    Ok(())
}

#[sealed_test]
fn empty_commit_type_config_still_disables_type() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = indoc::indoc!(
        r#"
        [commit_types]
        docs = {}
        "#
    );
    fs::write("cog.toml", settings)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("docs: update readme")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Commit type `docs` not allowed"));
    Ok(())
}

#[sealed_test]
fn explicit_config_path_is_used_after_leading_flags() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("custom.toml", r#"scopes = ["custom"]"#)?;

    for leading_flags in [vec!["-q"], vec!["-v"], vec!["-vv", "--quiet"]] {
        // Act
        Command::new(assert_cmd::cargo_bin!("cog"))
            .args(&leading_flags)
            .arg("--config")
            .arg("custom.toml")
            .arg("verify")
            .arg("feat(other): add login")
            // Assert
            .assert()
            .failure()
            .stderr(predicate::str::contains("Allowed scopes: custom"));
    }
    Ok(())
}

#[sealed_test]
fn explicit_config_path_with_equals_sign_is_used() -> Result<()> {
    // Arrange
    git_init()?;
    fs::write("custom.toml", r#"scopes = ["custom"]"#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("-q")
        .arg("--config=custom.toml")
        .arg("verify")
        .arg("feat(other): add login")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Allowed scopes: custom"));
    Ok(())
}

#[sealed_test]
fn init_is_not_blocked_by_invalid_config_after_leading_flags() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    fs::write("cog.toml", "unknown_setting = 1")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("-v")
        .arg("init")
        // Assert
        .assert()
        .stderr(predicate::str::contains("Nothing to do"))
        .stderr(predicate::str::contains("Invalid config file").not());
    Ok(())
}

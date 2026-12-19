use cocogitto_test_helpers::*;

use anyhow::Result;
use assert_cmd::Command;
use cmd_lib::run_cmd;
use predicates::prelude::predicate;
use sealed_test::prelude::*;

#[sealed_test]
fn cog_check_ok() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    git_commit("feat: feature")?;
    git_commit("fix: bug fix")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .success()
        .stderr(predicate::str::contains("No errored commits"));
    Ok(())
}

#[sealed_test]
fn cog_check_failure() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    git_commit("toto: feature")?;
    git_commit("fix: bug fix")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Found 1 non compliant commits"));
    Ok(())
}

#[sealed_test]
fn cog_check_from_latest_tag_ok() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    git_commit("toto: errored commit")?;
    git_commit("feat: feature")?;
    git_tag("1.0.0")?;
    git_commit("fix: bug fix")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        .arg("--from-latest-tag")
        // Assert
        .assert()
        .success()
        .stderr(predicate::str::contains("No errored commits"));
    Ok(())
}

#[sealed_test]
fn cog_check_from_latest_tag_failure() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    git_commit("toto: errored commit")?;
    git_commit("feat: feature")?;
    git_tag("1.0.0")?;
    git_commit("fix: bug fix")?;
    git_commit("toto: africa")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        .arg("--from-latest-tag")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Found 1 non compliant commits"));
    Ok(())
}

#[sealed_test]
fn cog_check_commit_range_ok() -> Result<()> {
    // Arrange
    git_init()?;
    let range_start = git_commit("chore: init")?;
    git_commit("feat: feature")?;
    let range_end = git_commit("fix: bug fix")?;
    let range = format!("{range_start}..{range_end}");

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        .arg(range)
        // Assert
        .assert()
        .success()
        .stderr(predicate::str::contains("No errored commits"));
    Ok(())
}

#[sealed_test]
fn cog_check_commit_range_failure() -> Result<()> {
    // Arrange
    git_init()?;
    let range_start = git_commit("chore: init")?;
    git_commit("toto: errored commit")?;
    git_commit("feat: feature")?;
    git_commit("fix: bug fix")?;
    let range_end = git_commit("toto: africa")?;
    let range = format!("{range_start}..{range_end}");

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        .arg(range)
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Found 2 non compliant commits"));
    Ok(())
}

#[sealed_test]
fn cog_check_from_latest_tag_and_commit_range_failure() -> Result<()> {
    // Arrange

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        .arg("--from-latest-tag")
        .arg("abcdef..fedcba")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "the argument '--from-latest-tag' cannot be used with '[RANGE]'",
        ));
    Ok(())
}

#[sealed_test]
fn cog_valid_commit_scopes() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore(beginnings): init")?;
    git_commit("feat(subsystem): feature")?;
    git_commit("fix(frontend): bug fix")?;

    let settings = r#"
        scopes = [
            "beginnings",
            "subsystem",
            "frontend",
        ]
    "#;
    std::fs::write("cog.toml", settings)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .success()
        .stderr(predicate::str::contains("No errored commits"));
    Ok(())
}

#[sealed_test]
fn cog_invalid_commit_scopes() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore(beginnings): init")?;
    git_commit("feat(subsystem): feature")?;
    git_commit("fix(frontend): bug fix")?;

    // "beginnings" is not a valid commit scope
    let settings = r#"
        scopes = [
            "subsystem",
            "frontend",
        ]
    "#;
    std::fs::write("cog.toml", settings)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .failure();
    Ok(())
}

#[sealed_test]
fn cog_check_fails_on_description_case() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", r#"description_case = "lowercase""#)?;
    git_commit("chore: init")?;
    git_commit("feat: Add login")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Found 1 non compliant commits"))
        .stderr(predicate::str::contains(
            "Commit description must start with a lowercase letter",
        ));
    Ok(())
}

#[sealed_test]
fn cog_check_fails_on_trailing_whitespace_in_summary() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", "disallow_trailing_whitespace = true")?;
    git_commit("chore: init")?;
    run_cmd!(git commit --allow-empty -q --cleanup=verbatim -m "feat: add login ")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("check")
        // Assert
        .assert()
        .failure()
        .stderr(predicate::str::contains("Found 1 non compliant commits"))
        .stderr(predicate::str::contains(
            "Commit summary ends with trailing whitespace",
        ));
    Ok(())
}

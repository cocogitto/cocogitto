use std::process::Command;

use cocogitto_test_helpers::*;

use anyhow::Result;
use assert_cmd::prelude::*;
use cmd_lib::run_cmd;
use indoc::indoc;
use predicates::prelude::*;
use sealed_test::prelude::*;

#[sealed_test]
fn verify_ok() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "chore: a commit message";
    let expected = indoc!(
        "a commit message (not committed) - now
            \tAuthor: Tom
            \tType: chore
            \tScope: none

            ",
    );

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success()
        .stderr(expected);

    Ok(())
}

#[sealed_test]
fn verify_with_scope() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "feat(feature): a commit message";
    let expected = indoc!(
        "a commit message (not committed) - now
            \tAuthor: Tom
            \tType: feat
            \tScope: feature

            ",
    );

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success()
        .stderr(expected);
    Ok(())
}

#[sealed_test]
fn verify_with_valid_scopes_setting_ok() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = r#"scopes = ["valid"]"#;
    run_cmd!(
        echo $settings > cog.toml;
    )?;

    let message = "feat(valid): a commit message";

    let expected = indoc!(
        "a commit message (not committed) - now
            \tAuthor: Tom
            \tType: feat
            \tScope: valid

            ",
    );

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success()
        .stderr(expected);
    Ok(())
}

#[sealed_test]
fn verify_with_invalid_scopes_setting_fails() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = r#"scopes = ["valid"]"#;
    run_cmd!(
        echo $settings > cog.toml;
    )?;

    let message = "feat(invalid): a commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure();
    Ok(())
}

#[sealed_test]
fn verify_with_empty_scopes_setting_fails() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = r#"scopes = []"#;
    run_cmd!(
        echo $settings > cog.toml;
    )?;

    let message = "feat(valid): a commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure();
    Ok(())
}

#[test]
fn verify_fails() -> Result<()> {
    // Arrange
    let message = "invalid message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure();

    Ok(())
}

#[test]
fn verify_with_unknown_commit_type_fails() -> Result<()> {
    // Arrange
    let message = "toto: la totomobile";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure();

    Ok(())
}

#[sealed_test]
fn verify_unknown_commit_type_lists_allowed_types() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "bad: commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains("Commit type `bad` not allowed"))
        .stderr(predicates::str::contains(
            "Allowed types: build, chore, ci, docs, feat, fix, perf, refactor, revert, style, test",
        ))
        .stderr(predicates::str::contains("[commit_types]"));

    Ok(())
}

#[sealed_test]
fn verify_unknown_commit_type_lists_custom_types() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = indoc!(
        r#"
        [commit_types]
        hotfix = { changelog_title = "Hotfixes" }
        docs = {}
        "#
    );
    std::fs::write("cog.toml", settings)?;
    let message = "bad: commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Allowed types: build, chore, ci, feat, fix, hotfix, perf, refactor, revert, style, test",
        ));

    Ok(())
}

#[sealed_test]
fn verify_unknown_commit_type_suggests_closest_type() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "feature: add a thing";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains("Did you mean `feat`?"));

    Ok(())
}

#[sealed_test]
fn verify_missing_separator_explains_expected_format() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "bad commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Missing commit type separator `:`",
        ))
        .stderr(predicates::str::contains(
            "Expected format: <type>[(<scope>)][!]: <description>",
        ))
        .stderr(predicates::str::contains("Allowed types: build, chore"))
        .stderr(predicates::str::contains("expected scope or type_separator").not())
        .stderr(predicates::str::contains("Caused by").not());

    Ok(())
}

#[sealed_test]
fn verify_missing_separator_after_known_type_suggests_fix() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "fix the login page";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Did you mean `fix: the login page`?",
        ));

    Ok(())
}

#[sealed_test]
fn verify_invalid_scope_lists_allowed_scopes() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", r#"scopes = ["api", "cli"]"#)?;
    let message = "feat(invalid): a commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Commit scope `invalid` not allowed",
        ))
        .stderr(predicates::str::contains("Allowed scopes: api, cli"));

    Ok(())
}

#[sealed_test]
fn verify_scope_with_scopes_disabled_says_so() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", "scopes = []")?;
    let message = "feat(api): a commit message";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "No scopes are allowed: `scopes` is empty in cog.toml",
        ));

    Ok(())
}

#[sealed_test]
fn should_not_ignore_merge_commit_by_default() -> Result<()> {
    // Arrange
    let message = "Merge toto into titi";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure();

    Ok(())
}

#[test]
fn should_ignore_merge_commit_with_ignore_flag() -> Result<()> {
    // Arrange
    let message = "Merge toto into titi";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("--ignore-merge-commits")
        .arg(message)
        // Assert
        .assert()
        .success();

    Ok(())
}

#[sealed_test]
fn should_ignore_merge_commit_via_config() -> Result<()> {
    // Arrange
    git_init()?;
    let settings = r#"ignore_merge_commits = true"#;

    run_cmd!(
        echo $settings > cog.toml;
        git add .;
        git commit -m "feat: cog.toml config"
    )?;

    let message = "Merge toto into titi";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success();

    Ok(())
}

#[test]
fn should_not_ignore_fixup_commit_by_default() -> Result<()> {
    // Arrange + Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("fixup! this commit is wrong")
        // Assert
        .assert()
        .failure();

    Ok(())
}

#[sealed_test(files = ["tests/assets/commit_message.txt"])]
fn verify_file_ok() -> Result<()> {
    // Arrange
    git_init()?;
    let expected = indoc!(
        "a commit message (not committed) - now
            \tAuthor: Tom
            \tType: chore
            \tScope: none

            ",
    );

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("--file")
        .arg("commit_message.txt")
        // Assert
        .assert()
        .success()
        .stderr(expected);

    Ok(())
}

#[test]
fn verify_with_not_existing_file_fails() -> Result<()> {
    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("--file")
        .arg("not_existing_file.txt")
        // Assert
        .assert()
        .failure();

    Ok(())
}

#[cfg(target_family = "unix")]
#[sealed_test(files = ["tests/assets/commit_message.txt"])]
fn verify_with_unreadable_file_fails() -> Result<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let file_name = "commit_message.txt";

    // Arrange
    let mut perms = fs::metadata(file_name)?.permissions();
    perms.set_mode(0o333); // write-only
    fs::set_permissions(file_name, perms)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg("--file")
        .arg(file_name)
        // Assert
        .assert()
        .failure();

    Ok(())
}

#[sealed_test]
fn verify_stdin_ok() -> Result<()> {
    use std::io::Write;
    use std::process::Stdio;

    // Arrange
    git_init()?;
    let message = "feat(grid): Add lightcycle battles to the grid";
    let expected = indoc!(
        "Add lightcycle battles to the grid (not committed) - now
            \tAuthor: Tom
            \tType: feat
            \tScope: grid

            ",
    );

    // Act
    let mut cmd = Command::new(assert_cmd::cargo_bin!("cog"));
    cmd.arg("verify")
        .arg("--file")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;

    // Write to stdin
    {
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin.write_all(message.as_bytes())?;
    }

    let output = child.wait_with_output()?;

    // Assert
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);

    Ok(())
}

#[test]
fn verify_stdin_fails() -> Result<()> {
    use std::io::Write;
    use std::process::Stdio;

    // Arrange
    let message = "invalid message";

    // Act
    let mut cmd = Command::new(assert_cmd::cargo_bin!("cog"));
    cmd.arg("verify")
        .arg("--file")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;

    // Write to stdin
    {
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin.write_all(message.as_bytes())?;
    }

    let output = child.wait_with_output()?;

    // Assert
    assert!(!output.status.success());

    Ok(())
}

#[sealed_test]
fn verify_trailing_whitespace_is_allowed_by_default() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "feat: add login ";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success();

    Ok(())
}

#[sealed_test]
fn verify_trailing_whitespace_in_summary_fails_when_disallowed() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", "disallow_trailing_whitespace = true")?;
    let message = "feat: add login\t";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Commit summary ends with trailing whitespace",
        ))
        .stderr(predicates::str::contains("disallow_trailing_whitespace"));

    Ok(())
}

#[sealed_test]
fn verify_trailing_whitespace_in_body_is_allowed_when_disallowed_in_summary() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", "disallow_trailing_whitespace = true")?;
    let message = "feat: add login\n\nA body line with trailing whitespace ";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success();

    Ok(())
}

#[sealed_test]
fn verify_uppercase_description_fails_when_lowercase_required() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", r#"description_case = "lowercase""#)?;
    let message = "feat(api): Add login";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Commit description must start with a lowercase letter",
        ))
        .stderr(predicates::str::contains(
            "Did you mean `feat(api): add login`?",
        ))
        .stderr(predicates::str::contains("description_case"));

    Ok(())
}

#[sealed_test]
fn verify_lowercase_description_fails_when_uppercase_required() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", r#"description_case = "uppercase""#)?;
    let message = "feat: add login";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "Commit description must start with an uppercase letter",
        ))
        .stderr(predicates::str::contains("Did you mean `feat: Add login`?"));

    Ok(())
}

#[sealed_test]
fn verify_description_starting_with_non_letter_passes_case_rule() -> Result<()> {
    // Arrange
    git_init()?;
    std::fs::write("cog.toml", r#"description_case = "uppercase""#)?;
    let message = "feat: `cog verify` reports trailing whitespace";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success();

    Ok(())
}

#[sealed_test]
fn verify_any_description_case_is_allowed_by_default() -> Result<()> {
    // Arrange
    git_init()?;
    let message = "feat: Add login";

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("verify")
        .arg(message)
        // Assert
        .assert()
        .success();

    Ok(())
}

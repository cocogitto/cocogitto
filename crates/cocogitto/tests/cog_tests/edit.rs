use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use cocogitto_test_helpers::*;

use anyhow::Result;
use assert_cmd::prelude::*;
use cmd_lib::run_fun;
use indoc::indoc;
use pretty_assertions::assert_eq;
use sealed_test::prelude::*;

/// Write an editor script passing the commit message file through `filter`
fn write_editor(filter: &str) -> Result<String> {
    let path = std::env::current_dir()?.join("editor.sh");
    let script = format!("#!/bin/sh\n{filter} \"$1\" > \"$1.new\"\nmv \"$1.new\" \"$1\"\n");

    fs::write(&path, script)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;

    Ok(path.to_string_lossy().into_owned())
}

#[sealed_test]
fn edit_keeps_body_and_footers() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    git_add("content", "file")?;
    git_commit(indoc!(
        "bad message

        First line of body.
        Second line.

        Reviewed-by: Z
        BREAKING CHANGE: the api
        is gone"
    ))?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("edit")
        .env(
            "EDITOR",
            write_editor("sed 's/^bad message/feat: good message/'")?,
        )
        .assert()
        .success();

    // Assert
    assert_eq!(
        git_log_head_message()?.trim_end(),
        indoc!(
            "feat: good message

            First line of body.
            Second line.

            Reviewed-by: Z
            BREAKING CHANGE: the api
            is gone"
        )
    );
    Ok(())
}

#[sealed_test]
fn edit_rewrites_several_commits_saved_with_crlf() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    git_add("first", "first")?;
    git_commit("bad message one\n\nfirst body")?;
    git_add("second", "second")?;
    git_commit("bad message two\n\nsecond body")?;
    let editor =
        write_editor(r#"sed -e 's/^bad message/feat: good message/' -e "s/\$/$(printf '\r')/""#)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("edit")
        .env("EDITOR", editor)
        .assert()
        .success();

    // Assert
    assert_eq!(
        run_fun!(git log -2 --pretty=%B)?.trim_end(),
        "feat: good message two\n\nsecond body\nfeat: good message one\n\nfirst body"
    );
    Ok(())
}

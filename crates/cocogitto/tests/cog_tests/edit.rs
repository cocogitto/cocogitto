use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use cocogitto_test_helpers::*;

use anyhow::Result;
use assert_cmd::prelude::*;
use indoc::indoc;
use pretty_assertions::assert_eq;
use sealed_test::prelude::*;

/// Write an editor script which only rewrites the "bad message" header
fn header_editor() -> Result<String> {
    let path = std::env::current_dir()?.join("editor.sh");

    fs::write(
        &path,
        indoc!(
            r#"#!/bin/sh
            sed 's/^bad message/feat: good message/' "$1" > "$1.new"
            mv "$1.new" "$1"
            "#
        ),
    )?;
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
        .env("EDITOR", header_editor()?)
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

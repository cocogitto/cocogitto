use std::path::Path;
use std::process::Command;
use std::{fs, process};

use cocogitto_test_helpers::*;

use anyhow::Result;
use assert_cmd::prelude::*;
use cmd_lib::{run_cmd, run_fun};
use pretty_assertions::assert_eq;
use sealed_test::prelude::*;

#[sealed_test]
fn install_hook_in_linked_worktree() -> Result<()> {
    // Arrange
    git_init()?;
    let script = "#!/bin/sh\necho \"hook installed\"\n";
    let config = format!("[git_hooks.commit-msg]\nscript = \"\"\"{script}\"\"\"\n");
    git_add(&config, "cog.toml")?;
    git_commit("chore: add commit-msg hook")?;

    let worktree_name = format!("../worktree-hook-test-{}", process::id());
    run_cmd!(git worktree add $worktree_name)?;
    std::env::set_current_dir(&worktree_name)?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("install-hook")
        .arg("commit-msg")
        .assert()
        .success();

    // Assert
    let hooks_dir = run_fun!(git rev-parse --git-path hooks)?;
    let hook_path = Path::new(hooks_dir.trim()).join("commit-msg");
    assert!(hook_path.exists(), "missing {}", hook_path.display());
    assert_eq!(fs::read_to_string(hook_path)?, script);

    Ok(())
}

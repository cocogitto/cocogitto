use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use anyhow::Result;
use assert_cmd::prelude::*;
use cocogitto_test_helpers::*;
use sealed_test::prelude::*;

#[sealed_test]
fn log_probes_the_configured_less_instead_of_the_one_on_path() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("feat: exercise the configured pager")?;
    fs::create_dir("path-bin")?;
    fs::write(
        "path-bin/less",
        "#!/bin/sh\nprintf 'less 529 (GNU regular expressions)\\n'\n",
    )?;
    fs::set_permissions("path-bin/less", fs::Permissions::from_mode(0o755))?;

    fs::create_dir("configured-bin")?;
    fs::write(
        "configured-bin/less",
        "#!/bin/sh\n\
         printf '%s\\n' \"$@\" >> pager-args\n\
         if [ \"$1\" = --version ]; then\n\
             printf 'BusyBox v1.37.0\\n'\n\
         else\n\
             /bin/cat >/dev/null\n\
         fi\n",
    )?;
    fs::set_permissions("configured-bin/less", fs::Permissions::from_mode(0o755))?;
    let path_bin = std::env::current_dir()?.join("path-bin");

    // Act
    let result = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("log")
        .env("PAGER", "./configured-bin/less")
        .env("PATH", path_bin)
        .assert();

    // Assert
    result.success();
    assert_eq!(fs::read_to_string("pager-args")?, "--version\n-R\n");
    Ok(())
}

#[sealed_test]
fn log_ignores_broken_pipe_when_the_pager_exits_early() -> Result<()> {
    // Arrange
    git_init()?;
    // Enough output to fill the pipe buffer, so writing fails once the pager is gone
    let summary = "a".repeat(16 * 1024);
    for _ in 0..10 {
        git_commit(&format!("feat: {summary}"))?;
    }

    // Act
    let result = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("log")
        // A pager that exits without reading its input, like quitting `less` with `q`
        .env("PAGER", "git --version")
        .assert();

    // Assert
    result.success();
    Ok(())
}

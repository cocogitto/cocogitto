mod bump;
mod changelog;
mod check;
mod commit;
mod config;
#[cfg(unix)]
mod edit;
mod get_version;
mod git_hooks;
mod init;
#[cfg(unix)]
mod log;
mod resolver_integration_test;
mod verify;

use anyhow::Result;
use assert_cmd::Command;
use cmd_lib::run_fun;

fn cog_bump_auto() -> Result<String> {
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("bump")
        .arg("--auto")
        .assert()
        .success();

    Ok(run_fun!(git log --format=%h -n 1)?)
}

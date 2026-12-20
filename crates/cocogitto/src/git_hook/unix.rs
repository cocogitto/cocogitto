use std::path::Path;
use std::process::{Command, ExitStatus};

use super::{hook_spawn_error, run_hook_command};
use crate::git::error::Git2Error;

const ENOEXEC: i32 = 8;

pub(super) fn run_hook(hook_path: &Path, args: &[String]) -> Result<ExitStatus, Git2Error> {
    match run_hook_command(Command::new(hook_path), args) {
        // The kernel returns ENOEXEC for a script without a shebang; run it through sh.
        Err(error) if error.raw_os_error() == Some(ENOEXEC) => {
            let mut command = Command::new("/bin/sh");
            command.arg(hook_path);
            run_hook_command(command, args).map_err(|error| hook_spawn_error(hook_path, error))
        }
        result => result.map_err(|error| hook_spawn_error(hook_path, error)),
    }
}

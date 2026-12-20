use std::fs::File;
use std::io::{self, BufRead, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

use once_cell::sync::Lazy;

use super::shebang::{interpreter_name, parse_shebang, Shebang};
use super::{hook_spawn_error, run_hook_command};
use crate::git::error::Git2Error;

#[derive(Default)]
struct WindowsEnvironment {
    git_root: Option<PathBuf>,
    shell: Option<PathBuf>,
}

impl WindowsEnvironment {
    fn detect() -> Self {
        let git_root = which::which("git")
            .ok()
            .and_then(|git| git_install_root(&git));
        let shell = resolve_windows_shell(which::which("sh").ok(), git_root.as_deref());
        Self { git_root, shell }
    }

    fn shell_path(&self) -> Result<&Path, Git2Error> {
        self.shell.as_deref().ok_or(Git2Error::GitHookShellNotFound)
    }

    fn resolve_interpreter(&self, interpreter: &str) -> Result<PathBuf, Git2Error> {
        let resolved = if is_sh_interpreter(interpreter) {
            None
        } else {
            resolve_windows_interpreter(interpreter, self.git_root.as_deref())
        };
        resolved_or_shell_program(interpreter, resolved, self.shell.as_deref())
    }
}

static WINDOWS_ENVIRONMENT: Lazy<WindowsEnvironment> = Lazy::new(WindowsEnvironment::detect);

fn windows_environment() -> &'static WindowsEnvironment {
    &WINDOWS_ENVIRONMENT
}

pub(super) fn run_hook(hook_path: &Path, args: &[String]) -> Result<ExitStatus, Git2Error> {
    run_hook_command(hook_command(hook_path, windows_environment())?, args)
        .map_err(|error| hook_spawn_error(hook_path, error))
}

enum HookHeader {
    NativeExecutable,
    Script { first_line: String },
}

fn read_hook_header(hook_path: &Path) -> io::Result<HookHeader> {
    let mut file = File::open(hook_path)?;
    // MZ marks a native Windows executable; it must run directly, not by a script interpreter.
    let mut magic = [0u8; 2];
    if file.read(&mut magic)? == magic.len() && magic == *b"MZ" {
        return Ok(HookHeader::NativeExecutable);
    }

    file.seek(SeekFrom::Start(0))?;
    let mut reader = io::BufReader::new(file);
    let mut first_line = String::new();
    reader.read_line(&mut first_line)?;
    Ok(HookHeader::Script { first_line })
}

fn hook_command(hook_path: &Path, environment: &WindowsEnvironment) -> Result<Command, Git2Error> {
    let header = read_hook_header(hook_path).map_err(|error| hook_spawn_error(hook_path, error))?;
    match header {
        HookHeader::NativeExecutable => Ok(Command::new(hook_path)),
        HookHeader::Script { first_line } => git_hook_command(hook_path, &first_line, environment),
    }
}

fn git_hook_command(
    hook_path: &Path,
    first_line: &str,
    environment: &WindowsEnvironment,
) -> Result<Command, Git2Error> {
    let Some(shebang) = parse_shebang(first_line)? else {
        return Ok(hook_program_command(
            environment.shell_path()?,
            hook_path,
            &[],
        ));
    };

    match shebang {
        Shebang::Env {
            interpreter,
            options,
            program,
            args,
        } => {
            let resolved_program = environment.resolve_interpreter(&program)?;
            let env_program = environment.resolve_interpreter(&interpreter)?;
            let mut command = Command::new(env_program);
            command.args(options.as_slice());
            command.arg(resolved_program);
            command.args(&args);
            command.arg(hook_path);
            Ok(command)
        }
        Shebang::Direct { interpreter, args } => {
            let resolved = environment.resolve_interpreter(&interpreter)?;
            Ok(hook_program_command(&resolved, hook_path, &args))
        }
    }
}

fn hook_program_command(program: &Path, hook_path: &Path, args: &[String]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command.arg(hook_path);
    command
}

fn resolved_or_shell_program(
    interpreter: &str,
    resolved: Option<PathBuf>,
    shell: Option<&Path>,
) -> Result<PathBuf, Git2Error> {
    if let Some(program) = resolved {
        return Ok(program);
    }
    if is_posix_shell(interpreter) {
        return shell
            .map(Path::to_path_buf)
            .ok_or(Git2Error::GitHookShellNotFound);
    }
    Err(Git2Error::GitHookInterpreterNotFound(
        interpreter.to_owned(),
    ))
}

fn is_sh_interpreter(interpreter: &str) -> bool {
    let name = interpreter_name(interpreter).to_ascii_lowercase();
    matches!(name.strip_suffix(".exe").unwrap_or(&name), "sh")
}

fn is_posix_shell(interpreter: &str) -> bool {
    let name = interpreter_name(interpreter).to_ascii_lowercase();
    matches!(
        name.strip_suffix(".exe").unwrap_or(&name),
        "sh" | "bash" | "zsh" | "ksh" | "dash"
    )
}

fn resolve_windows_interpreter(interpreter: &str, git_root: Option<&Path>) -> Option<PathBuf> {
    let path = Path::new(interpreter);
    if path.is_absolute() && path.is_file() {
        return Some(path.to_path_buf());
    }

    if let Some(windows_path) = msys_path_to_windows(interpreter) {
        if windows_path.is_file() {
            return Some(windows_path);
        }
    }

    // Shebangs use POSIX paths such as /bin/bash that do not exist on Windows;
    // look for them under the Git for Windows installation root.
    if let Some(posix_path) = interpreter.strip_prefix('/') {
        if let Some(root) = git_root {
            let relative = Path::new(posix_path);
            if let Some(found) =
                find_in_git_install([root.join(relative), root.join("usr").join(relative)])
            {
                return Some(found);
            }
        }
    }

    let name = interpreter_name(interpreter);
    if name == interpreter {
        if let Some(root) = git_root {
            if let Some(found) = find_in_git_install([
                root.join("usr").join("bin").join(name),
                root.join("bin").join(name),
                root.join("mingw64").join("bin").join(name),
            ]) {
                return Some(found);
            }
        }
    }
    if let Ok(found) = which::which(name) {
        return Some(found);
    }
    if name != interpreter {
        if let Ok(found) = which::which(interpreter) {
            return Some(found);
        }
    }
    None
}

fn msys_path_to_windows(interpreter: &str) -> Option<PathBuf> {
    let rest = interpreter.strip_prefix('/')?;
    let mut chars = rest.chars();
    let drive = chars.next()?;
    if chars.next()? != '/' || !drive.is_ascii_alphabetic() {
        return None;
    }
    let tail = chars.as_str().replace('/', "\\");
    Some(PathBuf::from(format!(
        "{}:\\{}",
        drive.to_ascii_uppercase(),
        tail
    )))
}

fn find_executable(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }

    let has_exe_extension = matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some(extension) if extension.eq_ignore_ascii_case("exe")
    );
    if !has_exe_extension {
        let mut executable = path.as_os_str().to_owned();
        executable.push(".exe");
        let executable = PathBuf::from(executable);
        if executable.is_file() {
            return Some(executable);
        }
    }

    None
}

fn git_install_root(git_executable: &Path) -> Option<PathBuf> {
    let root = git_executable.parent()?.parent()?;
    let in_mingw64 = root
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("mingw64"));
    if in_mingw64 {
        root.parent().map(Path::to_path_buf)
    } else {
        Some(root.to_path_buf())
    }
}

fn find_in_git_install(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find_map(|candidate| find_executable(&candidate))
}

fn resolve_windows_shell(sh_on_path: Option<PathBuf>, git_root: Option<&Path>) -> Option<PathBuf> {
    if let Some(sh) = sh_on_path {
        return Some(sh);
    }

    let root = git_root?;
    find_in_git_install([
        root.join("usr").join("bin").join("sh.exe"),
        root.join("bin").join("sh.exe"),
    ])
}

#[cfg(test)]
mod windows_shell_test {
    use std::fs;
    use std::path::PathBuf;

    use super::{
        git_install_root, msys_path_to_windows, resolve_windows_interpreter, resolve_windows_shell,
    };

    #[test]
    fn windows_shell_is_resolvable() {
        // Arrange
        let shell = super::windows_environment().shell.clone();

        // Act
        let sh = shell.expect("sh should be resolvable on Windows via Git for Windows");

        // Assert
        assert!(
            sh.is_file(),
            "resolved shell should exist on disk: {}",
            sh.display()
        );
        assert_eq!(
            sh.file_name().and_then(|name| name.to_str()),
            Some("sh.exe")
        );
    }

    #[test]
    fn path_shell_takes_priority() {
        // Arrange
        let shell = PathBuf::from("sh-from-path.exe");

        // Act
        let resolved = resolve_windows_shell(Some(shell.clone()), None);

        // Assert
        assert_eq!(resolved, Some(shell));
    }

    #[test]
    fn shell_falls_back_to_git_install_layout() {
        for relative in [PathBuf::from("usr").join("bin"), PathBuf::from("bin")] {
            // Arrange
            let root = tempfile::tempdir().expect("temp dir should be created");
            let expected = root.path().join(&relative).join("sh.exe");
            fs::create_dir_all(expected.parent().expect("shell path should have a parent"))
                .expect("shell dir should be created");
            fs::write(&expected, "").expect("shell stub should be written");

            // Act
            let resolved = resolve_windows_shell(None, Some(root.path()));

            // Assert
            assert_eq!(resolved, Some(expected));
        }
    }

    #[test]
    fn bare_interpreter_resolves_from_git_install_layout() {
        for relative in [
            PathBuf::from("usr").join("bin"),
            PathBuf::from("bin"),
            PathBuf::from("mingw64").join("bin"),
        ] {
            // Arrange
            let root = tempfile::tempdir().expect("temp dir should be created");
            let expected = root.path().join(&relative).join("bash.exe");
            fs::create_dir_all(
                expected
                    .parent()
                    .expect("interpreter path should have a parent"),
            )
            .expect("interpreter dir should be created");
            fs::write(&expected, "").expect("interpreter stub should be written");

            // Act
            let resolved = resolve_windows_interpreter("bash", Some(root.path()));

            // Assert
            assert_eq!(resolved, Some(expected));
        }
    }

    #[test]
    fn git_root_is_two_levels_above_git_executable() {
        // Arrange
        let git = PathBuf::from("git-root").join("cmd").join("git.exe");

        // Act
        let root = git_install_root(&git);

        // Assert
        assert_eq!(root, Some(PathBuf::from("git-root")));
    }

    #[test]
    fn git_root_skips_mingw64_directory() {
        // Arrange
        let git = PathBuf::from("git-root")
            .join("mingw64")
            .join("bin")
            .join("git.exe");

        // Act
        let root = git_install_root(&git);

        // Assert
        assert_eq!(root, Some(PathBuf::from("git-root")));
    }

    #[test]
    fn msys_path_converts_to_windows_drive_path() {
        // Act
        let converted = msys_path_to_windows("/c/Users/me/python.exe");

        // Assert
        assert_eq!(converted, Some(PathBuf::from(r"C:\Users\me\python.exe")));
        assert_eq!(msys_path_to_windows("/usr/bin/python3"), None);
    }

    #[test]
    fn msys_interpreter_resolves_existing_windows_file() {
        // Arrange
        let root = tempfile::tempdir().expect("temp dir should be created");
        let expected = root.path().join("python.exe");
        fs::write(&expected, "").expect("interpreter stub should be written");
        let raw = expected.to_string_lossy();
        let raw: &str = raw.as_ref();
        let raw = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        let (drive, rest) = raw
            .split_once(':')
            .expect("windows path should have a drive");
        let msys = format!("/{}{}", drive.to_ascii_lowercase(), rest.replace('\\', "/"));

        // Act
        let resolved = resolve_windows_interpreter(&msys, None);

        // Assert
        assert_eq!(resolved, Some(expected));
    }

    #[test]
    fn shell_is_none_without_path_or_git_root() {
        // Act
        let resolved = resolve_windows_shell(None, None);

        // Assert
        assert_eq!(resolved, None);
    }
}

#[cfg(test)]
mod hook_command_test {
    use std::ffi::OsStr;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{git_hook_command, hook_command, resolved_or_shell_program, WindowsEnvironment};
    use crate::git::error::Git2Error;

    fn environment_with_shell(shell: PathBuf) -> WindowsEnvironment {
        WindowsEnvironment {
            git_root: None,
            shell: Some(shell),
        }
    }

    fn environment_with_git_root(root: &Path) -> WindowsEnvironment {
        WindowsEnvironment {
            git_root: Some(root.to_path_buf()),
            shell: None,
        }
    }

    fn write_stub(root: &Path, relative: &Path) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("stub path should have a parent"))
            .expect("stub dir should be created");
        fs::write(&path, "").expect("stub should be written");
        path
    }

    #[test]
    fn no_shebang_runs_through_shell() {
        // Arrange
        let shell = PathBuf::from("sh-from-path.exe");
        let environment = environment_with_shell(shell.clone());

        // Act
        let command = git_hook_command(Path::new("hook"), "echo hook\n", &environment)
            .expect("command should be built");

        // Assert
        assert_eq!(Path::new(command.get_program()), shell.as_path());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("hook")]
        );
    }

    #[test]
    fn sh_shebang_runs_through_shell_with_args() {
        // Arrange
        let shell = PathBuf::from("sh-from-path.exe");
        let environment = environment_with_shell(shell.clone());

        // Act
        let command = git_hook_command(Path::new("hook"), "#!/bin/sh -e\n", &environment)
            .expect("command should be built");

        // Assert
        assert_eq!(Path::new(command.get_program()), shell.as_path());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("-e"), OsStr::new("hook")]
        );
    }

    #[test]
    fn posix_bash_shebang_runs_through_bash() {
        // Arrange
        let root = tempfile::tempdir().expect("temp dir should be created");
        let bash = write_stub(
            root.path(),
            &PathBuf::from("usr").join("bin").join("bash.exe"),
        );
        let environment = environment_with_git_root(root.path());

        // Act
        let command = git_hook_command(Path::new("hook"), "#!/bin/bash\n", &environment)
            .expect("command should be built");

        // Assert
        assert_eq!(Path::new(command.get_program()), bash.as_path());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("hook")]
        );
    }

    #[test]
    fn env_shebang_without_options_runs_program_directly() {
        // Arrange
        let root = tempfile::tempdir().expect("temp dir should be created");
        let interpreter = write_stub(
            root.path(),
            &PathBuf::from("usr")
                .join("bin")
                .join("fake-interpreter.exe"),
        );
        let environment = environment_with_git_root(root.path());

        // Act
        let command = git_hook_command(
            Path::new("hook"),
            "#!/usr/bin/env fake-interpreter /c\n",
            &environment,
        )
        .expect("command should be built");

        // Assert
        assert_eq!(Path::new(command.get_program()), interpreter.as_path());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("/c"), OsStr::new("hook")]
        );
    }

    #[test]
    fn env_shebang_with_options_runs_through_env() {
        // Arrange
        let root = tempfile::tempdir().expect("temp dir should be created");
        let env_program = write_stub(
            root.path(),
            &PathBuf::from("usr").join("bin").join("env.exe"),
        );
        let shell = PathBuf::from("sh-from-path.exe");
        let environment = WindowsEnvironment {
            git_root: Some(root.path().to_path_buf()),
            shell: Some(shell.clone()),
        };
        let first_line = "#!/usr/bin/env -i FOO=bar sh -e\n";

        // Act
        let command = git_hook_command(Path::new("hook"), first_line, &environment)
            .expect("command should be built");

        // Assert
        assert_eq!(Path::new(command.get_program()), env_program.as_path());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![
                OsStr::new("-i"),
                OsStr::new("FOO=bar"),
                shell.as_os_str(),
                OsStr::new("-e"),
                OsStr::new("hook"),
            ]
        );
    }

    #[test]
    fn native_executable_runs_directly() {
        // Arrange
        let root = tempfile::tempdir().expect("temp dir should be created");
        let hook = root.path().join("pre-commit");
        fs::write(&hook, b"MZ").expect("executable stub should be written");
        let environment = WindowsEnvironment::default();

        // Act
        let command =
            hook_command(&hook, &environment).expect("executable command should be built");

        // Assert
        assert_eq!(Path::new(command.get_program()), hook.as_path());
        assert!(command.get_args().next().is_none());
    }

    #[test]
    fn missing_shell_returns_actionable_error() {
        // Act
        let result = git_hook_command(
            Path::new("hook"),
            "echo hook\n",
            &WindowsEnvironment::default(),
        );

        // Assert
        assert!(matches!(result, Err(Git2Error::GitHookShellNotFound)));
        let message = Git2Error::GitHookShellNotFound.to_string();
        assert!(message.contains("Git for Windows"));
        assert!(message.contains("sh.exe"));
    }

    #[test]
    fn missing_posix_shell_falls_back_to_git_shell_with_args() {
        // Arrange
        let shell = Path::new("sh-from-path.exe");

        // Act
        let program = resolved_or_shell_program("/bin/zsh", None, Some(shell))
            .expect("posix shell hook should fall back to git shell");

        // Assert
        assert_eq!(program, shell);
    }

    #[test]
    fn missing_non_posix_interpreter_returns_actionable_error() {
        // Act
        let result =
            resolved_or_shell_program("python3", None, Some(Path::new("sh-from-path.exe")));

        // Assert
        assert!(matches!(
            result,
            Err(Git2Error::GitHookInterpreterNotFound(ref interpreter))
                if interpreter == "python3"
        ));
    }

    #[test]
    fn missing_interpreter_returns_actionable_error() {
        // Act
        let result = git_hook_command(
            Path::new("hook"),
            "#!/usr/bin/env missing-interpreter-for-test\n",
            &WindowsEnvironment::default(),
        );

        // Assert
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("missing interpreter should fail"),
        };
        assert!(matches!(
            error,
            Git2Error::GitHookInterpreterNotFound(ref interpreter)
                if interpreter == "missing-interpreter-for-test"
        ));
        assert!(error.to_string().contains("missing-interpreter-for-test"));
    }
}

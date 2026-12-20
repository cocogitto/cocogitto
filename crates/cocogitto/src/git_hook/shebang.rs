use std::collections::VecDeque;

use crate::git::error::Git2Error;

pub(super) enum Shebang {
    Direct {
        interpreter: String,
        args: Vec<String>,
    },
    Env {
        interpreter: String,
        options: EnvOptions,
        program: String,
        args: Vec<String>,
    },
}

pub(super) struct EnvOptions(Vec<String>);

impl EnvOptions {
    fn new(options: Vec<String>) -> Option<Self> {
        (!options.is_empty()).then_some(Self(options))
    }

    pub(super) fn as_slice(&self) -> &[String] {
        &self.0
    }
}

pub(super) fn parse_shebang(first_line: &str) -> Result<Option<Shebang>, Git2Error> {
    let Some(line) = first_line.strip_prefix("#!") else {
        return Ok(None);
    };
    parse_shebang_line(line.trim())
        .map(Some)
        .ok_or_else(|| Git2Error::GitHookInvalidShebang(first_line.trim_end().to_owned()))
}

fn parse_shebang_line(line: &str) -> Option<Shebang> {
    if line.is_empty() {
        return None;
    }
    let (interpreter, rest) = match line.split_once(|character: char| character.is_whitespace()) {
        Some((interpreter, rest)) => (interpreter, rest.trim_start()),
        None => (line, ""),
    };
    let args = if rest.is_empty() {
        Vec::new()
    } else {
        split_shebang_args(rest)?
    };

    if is_env_interpreter(interpreter) {
        let EnvCommand {
            options,
            program,
            args,
        } = parse_env_command(args)?;
        if let Some(options) = EnvOptions::new(options) {
            return Some(Shebang::Env {
                interpreter: interpreter.to_owned(),
                options,
                program,
                args,
            });
        }
        return Some(Shebang::Direct {
            interpreter: program,
            args,
        });
    }

    Some(Shebang::Direct {
        interpreter: interpreter.to_owned(),
        args,
    })
}

struct EnvCommand {
    options: Vec<String>,
    program: String,
    args: Vec<String>,
}

fn parse_env_command(args: Vec<String>) -> Option<EnvCommand> {
    let mut args = VecDeque::from(args);
    let mut options = Vec::new();
    // env accepts options and assignments before the program; keep them
    // for env.exe and unwrap split-string options to find the program.
    let program = loop {
        let arg = args.pop_front()?;
        if arg == "--" {
            break args.pop_front()?;
        }
        if let Some(value) = arg.strip_prefix("--split-string=") {
            push_env_split_tokens(&mut args, value)?;
            continue;
        }
        if let Some(value) = arg.strip_prefix("-S").filter(|value| !value.is_empty()) {
            push_env_split_tokens(&mut args, value)?;
            continue;
        }
        if arg == "-S" || arg == "--split-string" {
            let value = args.pop_front()?;
            push_env_split_tokens(&mut args, &value)?;
            continue;
        }
        if let Some(value) = arg.strip_prefix("-u").or_else(|| arg.strip_prefix("-C")) {
            options.push(arg.clone());
            if value.is_empty() {
                options.push(args.pop_front()?);
            }
            continue;
        }
        if let Some(value) = arg
            .strip_prefix("--unset")
            .or_else(|| arg.strip_prefix("--chdir"))
        {
            if value.is_empty() {
                options.push(arg.clone());
                options.push(args.pop_front()?);
                continue;
            }
            if value.starts_with('=') {
                options.push(arg);
                continue;
            }
        }
        if arg.starts_with('-') {
            options.push(arg);
            continue;
        }
        if is_env_assignment(&arg) {
            options.push(arg);
            continue;
        }
        break arg;
    };

    Some(EnvCommand {
        options,
        program,
        args: args.into_iter().collect(),
    })
}

fn push_env_split_tokens(args: &mut VecDeque<String>, value: &str) -> Option<()> {
    for token in split_shebang_args(value)?.into_iter().rev() {
        args.push_front(token);
    }
    Some(())
}

fn is_env_interpreter(interpreter: &str) -> bool {
    let name = interpreter_name(interpreter).to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name) == "env"
}

fn is_env_assignment(arg: &str) -> bool {
    let Some((name, _)) = arg.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first == '_' || first.is_ascii_alphabetic())
        && chars.all(|character| character == '_' || character.is_ascii_alphanumeric())
}

fn split_shebang_args(value: &str) -> Option<Vec<String>> {
    shell_words::split(value).ok()
}

pub(super) fn interpreter_name(interpreter: &str) -> &str {
    interpreter
        .rsplit(['/', '\\'])
        .next()
        .expect("rsplit yields at least one item")
}

#[cfg(test)]
mod shebang_test {
    use super::{parse_shebang, Shebang};
    use crate::git::error::Git2Error;

    fn parse_line(line: &str) -> Shebang {
        parse_shebang(line)
            .expect("shebang line should be valid")
            .expect("shebang should be present")
    }

    fn parse_direct(line: &str) -> (String, Vec<String>) {
        match parse_line(line) {
            Shebang::Direct { interpreter, args } => (interpreter, args),
            Shebang::Env { program, .. } => panic!("expected direct shebang, got env {program}"),
        }
    }

    fn parse_env(line: &str) -> (String, Vec<String>, String, Vec<String>) {
        match parse_line(line) {
            Shebang::Env {
                interpreter,
                options,
                program,
                args,
            } => (interpreter, options.as_slice().to_vec(), program, args),
            Shebang::Direct { interpreter, .. } => {
                panic!("expected env shebang, got {interpreter}")
            }
        }
    }

    #[test]
    fn parse_shebang_returns_none_without_shebang() {
        // Arrange
        let line = "echo hello\n";

        // Act
        let shebang = parse_shebang(line).expect("non-shebang line should not fail");

        // Assert
        assert!(shebang.is_none());
    }

    #[test]
    fn parse_shebang_rejects_empty_shebang() {
        // Act
        let error = match parse_shebang("#!\n") {
            Err(error) => error,
            Ok(_) => panic!("empty shebang should fail"),
        };

        // Assert
        assert!(matches!(error, Git2Error::GitHookInvalidShebang(_)));
    }

    #[test]
    fn parse_shebang_rejects_env_without_program() {
        // Act
        let error = match parse_shebang("#!/usr/bin/env -i\n") {
            Err(error) => error,
            Ok(_) => panic!("env shebang without program should fail"),
        };

        // Assert
        assert!(matches!(error, Git2Error::GitHookInvalidShebang(_)));
    }

    #[test]
    fn parse_shebang_keeps_interpreter_args() {
        // Arrange
        let line = "#!/usr/bin/python3 -u\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "/usr/bin/python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_splits_quoted_interpreter_args() {
        // Arrange
        let line = "#!/usr/bin/python3 -u \"some value\"\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "/usr/bin/python3");
        assert_eq!(args, vec!["-u", "some value"]);
    }

    #[test]
    fn parse_shebang_unwraps_env_program() {
        // Arrange
        let line = "#!/usr/bin/env python3\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert!(args.is_empty());
    }

    #[test]
    fn parse_shebang_unwraps_env_split_program() {
        // Arrange
        let line = "#!/usr/bin/env -S python3 -u\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_unwraps_attached_env_split_program() {
        // Arrange
        let line = "#!/usr/bin/env -Spython3 -u\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_unwraps_long_env_split_program() {
        // Arrange
        let line = "#!/usr/bin/env --split-string=python3 -u\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_splits_quoted_env_program() {
        // Arrange
        let line = "#!/usr/bin/env -S \"python3\" -u \"some value\"\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u", "some value"]);
    }

    #[test]
    fn parse_shebang_splits_quoted_env_split_string() {
        // Arrange
        let line = "#!/usr/bin/env --split-string=\"python3 -u\"\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_splits_separate_env_split_string() {
        // Arrange
        let line = "#!/usr/bin/env -S \"python3 -u\"\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_splits_separate_long_env_split_string() {
        // Arrange
        let line = "#!/usr/bin/env --split-string \"python3 -u\"\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_preserves_env_options_and_assignments() {
        // Arrange
        let line = "#!/usr/bin/env -S -i -u FOO -C /tmp NAME=value python3 -u\n";

        // Act
        let (interpreter, options, program, args) = parse_env(line);

        // Assert
        assert_eq!(interpreter, "/usr/bin/env");
        assert_eq!(options, vec!["-i", "-u", "FOO", "-C", "/tmp", "NAME=value"]);
        assert_eq!(program, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_preserves_attached_env_options() {
        // Arrange
        let line = "#!/usr/bin/env -uFOO -C/tmp --unset=BAR --chdir=/var python3 -u\n";

        // Act
        let (_, options, program, args) = parse_env(line);

        // Assert
        assert_eq!(
            options,
            vec!["-uFOO", "-C/tmp", "--unset=BAR", "--chdir=/var"]
        );
        assert_eq!(program, "python3");
        assert_eq!(args, vec!["-u"]);
    }

    #[test]
    fn parse_shebang_handles_env_option_terminator() {
        // Arrange
        let line = "#!/usr/bin/env -S -- python3 -u\n";

        // Act
        let (interpreter, args) = parse_direct(line);

        // Assert
        assert_eq!(interpreter, "python3");
        assert_eq!(args, vec!["-u"]);
    }
}

use std::env;

use super::{Context, Module};

use crate::{
    configs::custom::{CustomCommand, CustomConfig, CustomWhen},
    context::ContextCommand,
    formatter::StringFormatter,
    utils::{CommandError, CommandOutput},
};

/// Creates a custom module with some configuration
///
/// At least one configured `detect_*` rule must match, and any supplied `when` must succeed.
/// Without either of them, configuring a `command` is enough.
///
/// The content of the module itself is set by `command`. If it fails or prints nothing,
/// the whole module is hidden.
pub fn module<'a>(name: &str, context: &'a Context) -> Option<Module<'a>> {
    let config = get_config(name, context)?;
    if config.disabled {
        return None;
    }

    if let Some(os) = config.os.as_deref()
        && os != env::consts::OS
        && !(os == "unix" && cfg!(unix))
    {
        return None;
    }

    if config.require_repo && context.get_git_repo().is_err() {
        return None;
    }

    let has_detection = !config.detect.is_empty();
    if has_detection && !config.detect.is_match(context) {
        return None;
    }

    let enabled = match &config.when {
        Some(CustomWhen::Bool(value)) => *value,
        Some(CustomWhen::Command(when)) => {
            run_custom_command(when, name, config, context).is_some()
        }
        None => has_detection || config.command.is_some(),
    };
    if !enabled {
        return None;
    }

    let output = match &config.command {
        Some(command) => {
            let output = run_custom_command(command, name, config, context)?.stdout;
            if output.trim().is_empty() {
                return None;
            }
            Some(output)
        }
        None => None,
    };

    // Note: Forward config if `Module` ends up needing `config`
    let mut module = Module::new(format!("custom.{name}"), config.description.as_ref(), None);

    let variables_closure = |variable: &str| match variable {
        "output" => output.as_deref().map(str::trim).map(Ok),
        _ => None,
    };

    let parsed = StringFormatter::new(&config.format).and_then(|mut formatter| {
        formatter = formatter
            .map_meta(|var, _| match var {
                "symbol" => Some(config.symbol.as_ref()),
                _ => None,
            })
            .map_style(|variable| match variable {
                "style" => Some(Ok(config.style.as_ref())),
                _ => None,
            });

        if config.unsafe_no_escape {
            formatter = formatter.map_no_escaping(variables_closure)
        } else {
            formatter = formatter.map(variables_closure)
        }

        formatter.parse(None, Some(context))
    });

    match parsed {
        Ok(segments) => module.set_segments(segments),
        Err(error) => {
            log::warn!("Error in module `custom.{name}`:\n{error}");
        }
    }
    Some(module)
}

/// Gets the config for the custom module, handling the case where the module is not defined
fn get_config<'a>(module_name: &str, context: &'a Context) -> Option<&'a CustomConfig> {
    let modules = &context.config.typed.custom;
    let config = modules.get(module_name);

    if config.is_some() {
        return config;
    } else if !modules.is_empty() {
        log::debug!(
            "top level format contains custom module {module_name:?}, but no configuration was provided. Configuration for the following modules were provided: {:?}",
            modules.keys().collect::<Vec<_>>(),
        );
    } else {
        log::debug!(
            "top level format contains custom module {module_name:?}, but no configuration was provided.",
        );
    }
    None
}

/// Run `cmd`, directly or in the configured `shell`, returning its output if it exits successfully.
fn run_custom_command(
    cmd: &CustomCommand,
    name: &str,
    config: &CustomConfig,
    context: &Context,
) -> Option<CommandOutput> {
    let result = match cmd {
        CustomCommand::Direct(args) => {
            let (program, args) = args.split_first()?;
            let mut command = context.command(&**program);
            command.args(args.iter().map(AsRef::<str>::as_ref));
            run_command(&mut command, config)
        }
        CustomCommand::Shell(script) => {
            let (shell, shell_args) = config.shell.0.split_first()?;

            let mut command = context.command(&**shell);
            command.args(shell_args.iter().map(AsRef::<str>::as_ref));
            if config.use_stdin {
                command.stdin(&**script);
            } else {
                command.arg(&**script);
            }
            run_command(&mut command, config)
        }
    };

    match result {
        Ok(output) => Some(output),
        Err(CommandError::TimedOut) => {
            log::warn!(
                "Command in module `custom.{name}` timed out. You can also set ignore_timeout to true for this module to allow it to keep executing."
            );
            None
        }
        Err(error) => {
            log::debug!("Command in module `custom.{name}` failed: {error}");
            None
        }
    }
}

fn run_command(
    command: &mut ContextCommand,
    config: &CustomConfig,
) -> Result<CommandOutput, CommandError> {
    if config.ignore_timeout {
        command.no_timeout();
    }
    command.lossy_output().run()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use crate::context::Shell;
    use crate::test::{COMMON_GIT_PROVIDERS, ModuleRenderer, fixture_repo};
    use crate::utils::CommandOutput;
    use nu_ansi_term::Color;
    use std::fs::File;
    use std::io;

    #[cfg(not(windows))]
    const SHELL: &[&str] = &["/bin/sh"];
    #[cfg(windows)]
    const SHELL: &[&str] = &["cmd"];

    #[cfg(not(windows))]
    const FAILING_COMMAND: &str = "false";
    #[cfg(windows)]
    const FAILING_COMMAND: &str = "color 00";

    const UNKNOWN_COMMAND: &str = "ydelsyiedsieudleylse dyesdesl";

    fn render_cmd(cmd: &str) -> io::Result<Option<String>> {
        let dir = tempfile::tempdir()?;
        let cmd = cmd.to_owned();
        let shell = SHELL
            .iter()
            .map(std::borrow::ToOwned::to_owned)
            .collect::<Vec<_>>();
        let out = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "$output"
                command = cmd
                shell = shell
                when = true
                ignore_timeout = true
            })
            .collect();
        dir.close()?;
        Ok(out)
    }

    fn render_when(cmd: &str) -> io::Result<bool> {
        let dir = tempfile::tempdir()?;
        let cmd = cmd.to_owned();
        let shell = SHELL
            .iter()
            .map(std::borrow::ToOwned::to_owned)
            .collect::<Vec<_>>();
        let out = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                when = cmd
                shell = shell
                ignore_timeout = true
            })
            .collect()
            .is_some();
        dir.close()?;
        Ok(out)
    }

    #[test]
    fn when_returns_right_value() -> io::Result<()> {
        assert!(render_cmd("echo hello")?.is_some());
        assert!(render_cmd(FAILING_COMMAND)?.is_none());
        Ok(())
    }

    #[test]
    fn when_returns_false_if_invalid_command() -> io::Result<()> {
        assert!(!render_when(UNKNOWN_COMMAND)?);
        Ok(())
    }

    #[test]
    #[cfg(not(windows))]
    fn command_returns_right_string() -> io::Result<()> {
        assert_eq!(render_cmd("echo hello")?, Some("hello".into()));
        assert_eq!(render_cmd("echo 강남스타일")?, Some("강남스타일".into()));
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    fn command_returns_right_string() -> io::Result<()> {
        assert_eq!(render_cmd("echo hello")?, Some("hello".into()));
        assert_eq!(render_cmd("echo 강남스타일")?, Some("강남스타일".into()));
        Ok(())
    }

    #[test]
    #[cfg(not(windows))]
    fn command_ignores_stderr() -> io::Result<()> {
        assert_eq!(render_cmd("echo foo 1>&2; echo bar")?, Some("bar".into()));
        assert_eq!(render_cmd("echo foo; echo bar 1>&2")?, Some("foo".into()));
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    fn command_ignores_stderr() -> io::Result<()> {
        assert_eq!(render_cmd("echo foo 1>&2 & echo bar")?, Some("bar".into()));
        assert_eq!(render_cmd("echo foo& echo bar 1>&2")?, Some("foo".into()));
        Ok(())
    }

    #[test]
    fn command_can_fail() -> io::Result<()> {
        assert_eq!(render_cmd(FAILING_COMMAND)?, None);
        assert_eq!(render_cmd(UNKNOWN_COMMAND)?, None);
        Ok(())
    }

    #[test]
    fn cwd_command() -> io::Result<()> {
        let dir = tempfile::tempdir()?;

        let mut f = File::create(dir.path().join("a.txt"))?;
        write!(f, "hello")?;
        f.sync_all()?;

        let cat = if cfg!(windows) { "type" } else { "cat" };
        let cmd = format!("{cat} a.txt");
        let shell = SHELL.to_vec();

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                command = cmd
                shell = shell
                when = true
                ignore_timeout = true
            })
            .collect();
        let expected = Some(format!("{}", Color::Green.bold().paint("hello ")));

        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn cwd_when() -> io::Result<()> {
        let dir = tempfile::tempdir()?;

        File::create(dir.path().join("a.txt"))?.sync_all()?;

        let cat = if cfg!(windows) { "type" } else { "cat" };
        let cmd = format!("{cat} a.txt");
        let shell = SHELL.to_vec();

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                when = cmd
                shell = shell
                ignore_timeout = true
            })
            .collect();
        let expected = Some("test".to_owned());

        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn scripts_are_arguments_by_default() {
        for (shell, expected) in [
            (vec!["sh"], "sh -c script"),
            (vec!["/bin/bash"], "/bin/bash --noprofile --norc -c script"),
            (vec!["zsh"], "zsh -f -c script"),
            (vec!["tcsh"], "tcsh -f -c script"),
            (vec!["fish"], "fish --no-config -c script"),
            (vec!["pwsh"], "pwsh -NoProfile -Command script"),
            (
                vec!["powershell.exe"],
                "powershell.exe -NoProfile -Command script",
            ),
            (vec!["cmd"], "cmd /D /C script"),
            (vec!["nu"], "nu --no-config-file -c script"),
            (vec!["other", "--eval"], "other --eval script"),
            (vec!["bash", "--norc", "-c"], "bash --norc -c script"),
        ] {
            let actual = ModuleRenderer::new("custom.test")
                .cmd(expected, mock_output("ok"))
                .config(toml::toml! {
                    [custom.test]
                    format = "$output"
                    shell = shell
                    command = "script"
                })
                .collect();
            assert_eq!(actual.as_deref(), Some("ok"), "{expected}");
        }
    }

    #[test]
    fn tcsh_reads_scripts_from_stdin_without_startup_files() {
        let actual = ModuleRenderer::new("custom.test")
            .cmd("tcsh -f", mock_output("ok"))
            .config(toml::toml! {
                [custom.test]
                format = "$output"
                shell = "tcsh"
                use_stdin = true
                command = "script"
            })
            .collect();
        assert_eq!(actual.as_deref(), Some("ok"));
    }

    #[test]
    fn use_stdin_false() -> io::Result<()> {
        let dir = tempfile::tempdir()?;

        let shell = if cfg!(windows) {
            vec![
                "powershell".to_owned(),
                "-NoProfile".to_owned(),
                "-Command".to_owned(),
            ]
        } else {
            vec!["sh".to_owned(), "-c".to_owned()]
        };

        // `use_stdin = false` doesn't like Korean on Windows
        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                command = "echo test"
                when = true
                use_stdin = false
                shell = shell
                ignore_timeout = true
            })
            .collect();
        let expected = Some(format!("{}", Color::Green.bold().paint("test ")));

        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn use_stdin_true() -> io::Result<()> {
        let dir = tempfile::tempdir()?;

        let shell = if cfg!(windows) {
            vec![
                "powershell".to_owned(),
                "-NoProfile".to_owned(),
                "-Command".to_owned(),
                "-".to_owned(),
            ]
        } else {
            vec!["sh".to_owned()]
        };

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                command = "echo 강남스타일"
                when = true
                use_stdin = true
                ignore_timeout = true
                shell = shell
            })
            .collect();
        let expected = Some(format!("{}", Color::Green.bold().paint("강남스타일 ")));

        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    #[cfg(not(windows))]
    fn when_true_with_string() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                shell = ["sh"]
                when = "true"
                ignore_timeout = true
            })
            .collect();
        let expected = Some("test".to_string());
        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    #[cfg(not(windows))]
    fn when_false_with_string() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                shell = ["sh"]
                when = "false"
                ignore_timeout = true
            })
            .collect();
        let expected = None;
        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn when_true_with_bool() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                when = true
            })
            .collect();
        let expected = Some("test".to_string());
        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    #[cfg(not(windows))]
    fn when_false_with_bool() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                when = false
            })
            .collect();
        let expected = None;
        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn timeout_short_cmd() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;

        let shell = if cfg!(windows) {
            "powershell".to_owned()
        } else {
            "sh".to_owned()
        };

        let when = if cfg!(windows) {
            "$true".to_owned()
        } else {
            "true".to_owned()
        };

        // Use a long timeout to ensure that the test doesn't fail
        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                command_timeout = 100_000
                [custom.test]
                format = "test"
                when = when
                shell = shell
                ignore_timeout = false
            })
            .collect();
        let expected = Some("test".to_owned());
        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn timeout_cmd() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;

        let shell = if cfg!(windows) {
            "powershell".to_owned()
        } else {
            "sh".to_owned()
        };

        // Use a long timeout to ensure that the test doesn't fail
        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "test"
                when = "sleep 3"
                shell = shell
                ignore_timeout = false
            })
            .collect();
        let expected = None;
        assert_eq!(expected, actual);

        dir.close()
    }

    fn mock_output(stdout: &str) -> Option<CommandOutput> {
        Some(CommandOutput {
            stdout: stdout.to_string(),
            stderr: String::new(),
        })
    }

    #[test]
    fn direct_command_and_when_need_no_shell() {
        let actual = ModuleRenderer::new("custom.test")
            .cmd("starship-test-when a b", mock_output(""))
            .cmd("starship-test-command c d", mock_output("out\n"))
            .config(toml::toml! {
                [custom.test]
                format = "$output"
                command = ["starship-test-command", "c", "d"]
                when = ["starship-test-when", "a", "b"]
            })
            .collect();
        assert_eq!(Some("out".to_string()), actual);
    }

    #[test]
    fn direct_command_runs_a_real_program() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "$output"
                command = ["git", "--version"]
                ignore_timeout = true
            })
            .collect();
        assert!(actual.is_some_and(|output| output.starts_with("git version")));
        dir.close()
    }

    #[test]
    fn failed_or_blank_command_hides_the_module() {
        for output in [None, mock_output(""), mock_output(" \n\t")] {
            let actual = ModuleRenderer::new("custom.test")
                .cmd("starship-test-command", output)
                .config(toml::toml! {
                    [custom.test]
                    symbol = "S "
                    format = "literal $symbol"
                    command = ["starship-test-command"]
                    when = true
                })
                .collect();
            assert_eq!(None, actual);
        }
    }

    #[test]
    fn string_commands_require_shell() {
        for config in [
            toml::toml! {
                [custom.test]
                format = "test"
                command = "echo test"
            },
            toml::toml! {
                [custom.test]
                format = "test"
                when = "true"
            },
        ] {
            let actual = ModuleRenderer::new("custom.test")
                .env("STARSHIP_SHELL", "starship-test-shell")
                .cmd("starship-test-shell", mock_output("test"))
                .config(config)
                .collect();
            assert_eq!(None, actual);
        }
    }

    #[test]
    fn detect_files_gates_command() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let render = || {
            ModuleRenderer::new("custom.test")
                .path(dir.path())
                .cmd("starship-test-command", mock_output("out"))
                .config(toml::toml! {
                    [custom.test]
                    format = "$output"
                    command = ["starship-test-command"]
                    detect_files = ["marker"]
                })
                .collect()
        };

        assert_eq!(None, render());
        File::create(dir.path().join("marker"))?.sync_all()?;
        assert_eq!(Some("out".to_string()), render());

        dir.close()
    }

    #[test]
    fn detect_env_vars() {
        let render = || {
            ModuleRenderer::new("custom.test").config(toml::toml! {
                [custom.test]
                format = "test"
                detect_env_vars = ["STARSHIP_TEST_VAR"]
            })
        };

        assert_eq!(None, render().collect());
        let actual = render().env("STARSHIP_TEST_VAR", "1").collect();
        assert_eq!(Some("test".to_string()), actual);
    }

    #[test]
    fn detection_and_when_must_both_match() {
        let render = |detected, when| {
            let renderer = ModuleRenderer::new("custom.test")
                .cmd("starship-test-when", when)
                .config(toml::toml! {
                    [custom.test]
                    format = "test"
                    detect_env_vars = ["STARSHIP_TEST_VAR"]
                    when = ["starship-test-when"]
                });
            let renderer = if detected {
                renderer.env("STARSHIP_TEST_VAR", "1")
            } else {
                renderer
            };
            renderer.collect()
        };

        assert_eq!(None, render(false, mock_output("")));
        assert_eq!(None, render(true, None));
        assert_eq!(Some("test".to_string()), render(true, mock_output("")));
    }

    #[test]
    fn empty_config_or_command_is_hidden() {
        for config in [
            toml::toml! {
                [custom.test]
                format = "test"
            },
            toml::toml! {
                [custom.test]
                format = "test"
                command = []
                when = true
            },
            toml::toml! {
                [custom.test]
                format = "test"
                command = ""
                shell = ["sh"]
                when = true
            },
        ] {
            let actual = ModuleRenderer::new("custom.test").config(config).collect();
            assert_eq!(None, actual);
        }
    }

    #[test]
    fn disabled() {
        let actual = ModuleRenderer::new("custom.test")
            .config(toml::toml! {
                [custom.test]
                disabled = true
                when = true
                format = "test"
            })
            .collect();
        let expected = None;
        assert_eq!(expected, actual);
    }

    #[test]
    fn test_render_require_repo_not_in() -> io::Result<()> {
        let repo_dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(repo_dir.path())
            .config(toml::toml! {
                [custom.test]
                when = true
                require_repo = true
                format = "test"
            })
            .collect();
        let expected = None;
        assert_eq!(expected, actual);
        repo_dir.close()
    }

    #[test]
    fn test_render_require_repo_in() -> io::Result<()> {
        for &mode in COMMON_GIT_PROVIDERS {
            let repo_dir = fixture_repo(mode)?;

            let actual = ModuleRenderer::new("custom.test")
                .path(repo_dir.path())
                .config(toml::toml! {
                    [custom.test]
                    when = true
                    require_repo = true
                    format = "test"
                })
                .collect();
            let expected = Some("test".to_string());
            assert_eq!(expected, actual);
            repo_dir.close()?;
        }
        Ok(())
    }

    #[test]
    fn output_is_escaped() -> io::Result<()> {
        let dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "$output"
                command = ["starship-test-command"]
            })
            .cmd("starship-test-command", mock_output("`to_be_escaped`"))
            .shell(Shell::Bash)
            .collect();
        let expected = Some("\\\\`to_be_escaped\\\\`".to_string());
        assert_eq!(expected, actual);

        dir.close()
    }

    #[test]
    fn unsafe_no_escape() -> io::Result<()> {
        let dir = tempfile::tempdir()?;

        let actual = ModuleRenderer::new("custom.test")
            .path(dir.path())
            .config(toml::toml! {
                [custom.test]
                format = "$output"
                command = ["starship-test-command"]
                unsafe_no_escape = true
            })
            .cmd("starship-test-command", mock_output("`to_be_escaped`"))
            .shell(Shell::Bash)
            .collect();
        let expected = Some("`to_be_escaped`".to_string());
        assert_eq!(expected, actual);

        dir.close()
    }
}

use std::borrow::Cow;
use std::path::Path;

use crate::config::{DetectConfig, StarshipConfig, VecOr};

use serde::{Deserialize, Serialize};

/// A command to execute for a custom module.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum CustomCommand {
    /// A script executed by the explicitly configured `shell`
    Shell(Box<str>),
    /// A program and its arguments, executed without a shell
    Direct(Vec<Box<str>>),
}

/// Condition controlling whether a custom module is shown.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum CustomWhen {
    Bool(bool),
    Command(CustomCommand),
}

#[derive(Clone, Debug, PartialEq, Serialize, StarshipConfig)]
#[cfg_attr(
    feature = "config-schema",
    derive(schemars::JsonSchema),
    schemars(
        deny_unknown_fields,
        transform = crate::config::populate_flattened_defaults::<Self>
    )
)]
#[serde(default)]
pub struct CustomConfig {
    pub format: Cow<'static, str>,
    pub symbol: Cow<'static, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<CustomCommand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<CustomWhen>,
    pub require_repo: bool,
    pub shell: VecOr<Box<str>>,
    pub description: Cow<'static, str>,
    pub style: Cow<'static, str>,
    pub disabled: bool,
    #[serde(flatten)]
    pub detect: DetectConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<Box<str>>,
    pub use_stdin: bool,
    pub ignore_timeout: bool,
    pub unsafe_no_escape: bool,
}

impl CustomConfig {
    pub(crate) fn prepare(&mut self, name: &str) -> Result<(), &'static str> {
        let when = match &self.when {
            Some(CustomWhen::Command(cmd)) => Some(cmd),
            _ => None,
        };
        let mut uses_shell = false;
        for cmd in self.command.iter().chain(when) {
            match cmd {
                CustomCommand::Shell(script) => {
                    if script.trim().is_empty() {
                        return Err("expected a non-empty script in `command` or `when`");
                    }
                    uses_shell = true;
                }
                CustomCommand::Direct(args) => {
                    if args.first().is_none_or(|program| program.trim().is_empty()) {
                        return Err("expected a program name in `command` or `when`");
                    }
                }
            }
        }
        if !uses_shell {
            if !self.shell.0.is_empty() {
                log::warn!(
                    "Unused `shell` in `custom.{name}`: neither `command` nor `when` is a string"
                );
            }
            return Ok(());
        }
        let Some((shell, args)) = self.shell.0.split_first() else {
            return Err("string commands require `shell`. Use an array to run without a shell");
        };
        if shell.trim().is_empty() {
            return Err("expected a program name in `shell`");
        }
        if !args.is_empty() {
            return Ok(());
        }

        let exe = Path::new(&**shell)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let flags: &[&str] = match (exe.strip_suffix(".exe").unwrap_or(&exe), self.use_stdin) {
            ("pwsh" | "powershell", false) => &["-NoProfile", "-Command"],
            ("pwsh" | "powershell", true) => &["-NoProfile", "-Command", "-"],
            ("cmd", false) => &["/D", "/C"],
            ("nu", false) => &["--no-config-file", "-c"],
            ("bash", false) => &["--noprofile", "--norc", "-c"],
            ("bash", true) => &["--noprofile", "--norc"],
            ("zsh" | "tcsh", false) => &["-f", "-c"],
            ("zsh" | "tcsh", true) => &["-f"],
            ("fish", false) => &["--no-config", "-c"],
            ("fish", true) => &["--no-config"],
            ("sh" | "dash" | "ksh", false) => &["-c"],
            ("sh" | "dash" | "ksh", true) => &[],
            _ => return Err("specify explicit shell arguments for this shell and input mode"),
        };
        self.shell.0.extend(flags.iter().copied().map(Box::from));
        Ok(())
    }
}

impl Default for CustomConfig {
    fn default() -> Self {
        Self {
            format: Cow::Borrowed("[$symbol($output )]($style)"),
            symbol: Cow::Borrowed(""),
            command: None,
            when: None,
            require_repo: false,
            shell: VecOr::default(),
            description: Cow::Borrowed("<custom config>"),
            style: Cow::Borrowed("green bold"),
            disabled: false,
            detect: DetectConfig::default(),
            os: None,
            use_stdin: false,
            ignore_timeout: false,
            unsafe_no_escape: false,
        }
    }
}

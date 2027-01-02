# Custom commands

A custom module can display a command's output or a fixed message.

```toml
[custom.git-email]
command = ["git", "config", "user.email"]
require_repo = true
```

Starship runs the first item in the array as a program and passes the remaining
items as arguments. For pipes, redirects, variables or shell builtins, use a
string and specify the [shell](#custom-command-shell).

```toml
[custom.greeting]
command = 'echo "Hello, $USER"'
shell = "sh"
```

> [!IMPORTANT]
> Commands run in a separate process, even if you set `shell` to the shell
> you're using. Exported environment variables carry over. Don't rely on
> aliases, functions or local variables from your interactive session.

### When a module appears

By default, Starship runs `command` on every prompt that includes the module.
Use these options to limit when it runs:

1. `os` and `require_repo` restrict the operating system and working directory.
2. If you set any `detect_*` rules, detection must succeed.
3. Starship checks `when` last. It must be `true` or a command that exits with
   status 0. `when = false` always hides the module.

For example, this label appears only in directories containing `Cargo.toml`
where Git reports no unstaged changes to tracked files:

```toml
[custom.clean]
detect_files = ["Cargo.toml"]
when = ["git", "diff", "--quiet"]
format = "[no unstaged changes](green) "
```

For a fixed label, omit `command` and set a detection rule or `when`. Use
`when = true` to always show it.

```toml
[custom.label]
when = true
format = "[local](green) "
```

If you set `command`, Starship runs it even when `format` omits `$output`.
A nonzero exit status or blank output hides the entire module, including its symbol.

### Ordering

`$custom` shows modules in the order you defined them. To position one separately,
use its full name in braces in the top-level `format`. For example,
`format = '${custom.label}$directory$custom'` puts the label before the directory
and all remaining custom modules after it.

### Options

| Option              | Default                         | Description                                                                                                                           |
| ------------------- | ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `command`           | unset                           | Program and arguments as an array, or a script as a string.                                                                           |
| `when`              | unset                           | Boolean or command. Only the exit status matters.                                                                                     |
| `require_repo`      | `false`                         | Only show the module inside a Git repository.                                                                                         |
| `shell`             | unset                           | Required for string commands in either `command` or `when`.                                                                           |
| `description`       | `'<custom config>'`             | Description shown by `starship explain`.                                                                                              |
| `unsafe_no_escape`  | `false`                         | Insert output without [escaping](#custom-output-escaping).                                                                            |
| `detect_files`      | `[]`                            | File names in the current directory.                                                                                                  |
| `detect_folders`    | `[]`                            | Folder names in the current directory.                                                                                                |
| `detect_extensions` | `[]`                            | File extensions in the current directory.                                                                                             |
| `detect_env_vars`   | `[]`                            | Match a set variable. A set variable prefixed with `!` vetoes detection. With only negated names, detection succeeds if none are set. |
| `symbol`            | `''`                            | Value of `$symbol`.                                                                                                                   |
| `style`             | `'green bold'`                  | Value of `$style` in style strings.                                                                                                   |
| `format`            | `'[$symbol($output )]($style)'` | Module format. `$output` contains stdout with surrounding whitespace removed.                                                         |
| `disabled`          | `false`                         | Disable this module.                                                                                                                  |
| `os`                | unset                           | Restrict to an [operating system](https://doc.rust-lang.org/std/env/consts/constant.OS.html) or use `unix` for all Unix-like systems. |
| `use_stdin`         | `false`                         | Pass scripts on stdin (`true`) or as the last shell argument (`false`).                                                               |
| `ignore_timeout`    | `false`                         | Let commands run past `command_timeout`.                                                                                              |

### Custom command shell {#custom-command-shell}

`shell` accepts a program name or an array containing the program and its arguments.
It applies only to string commands.

Starship appends the script as the last argument. If you give only the shell
name or path, Starship adds these flags:

| Shell                | Flags                   |
| -------------------- | ----------------------- |
| `sh`, `dash`, `ksh`  | `-c`                    |
| `bash`               | `--noprofile --norc -c` |
| `zsh`                | `-f -c`                 |
| `fish`               | `--no-config -c`        |
| `nu`                 | `--no-config-file -c`   |
| `powershell`, `pwsh` | `-NoProfile -Command`   |
| `cmd`                | `/D /C`                 |

For other shells, include the flags yourself. If you supply any arguments,
Starship uses them exactly as given. For example, `shell = ["fish", "-c"]`
allows fish to load its configuration.

Command arguments may be visible in process listings. To send a script over
stdin instead, set `use_stdin = true` and configure the shell to read stdin:

```toml
[custom.time]
command = "Get-Date -Format HH:mm"
shell = ["pwsh", "-NoProfile", "-Command", "-"]
use_stdin = true
```

With stdin, Starship omits `-c` and adds `-` after PowerShell's `-Command`.
For `cmd` and `nu`, supply your own arguments if you use stdin.

Some startup files can still run, such as the file named by `BASH_ENV`.
Avoid starting Starship in these files, which can cause an infinite loop.

### Output escaping {#custom-output-escaping}

Starship escapes shell metacharacters and displays terminal control characters as
text. It preserves line breaks, tabs, SGR styling and HTTP(S) hyperlinks.

> [!WARNING]
> Only set `unsafe_no_escape = true` if you trust the output. Your shell may execute
> parts of it, such as text between backticks, when displaying the prompt.

### Migrating to v2

- Set `shell` for string commands or switch to arrays. Starship no longer picks a
  shell from `STARSHIP_SHELL` or the operating system.
- Scripts now default to a command-line argument. If you supplied shell flags
  for stdin, set `use_stdin = true` or change the flags to accept an argument.
- If you used both detection and `when`, both must now pass. Previously either
  could show the module.
- A command without detection or `when` now runs by default. Set `disabled = true`
  to keep it inactive.
- A failed or blank command now hides the entire module. For a label that depends
  only on exit status, move the command to `when`.
- Replace `files`, `extensions` and `directories` with `detect_files`,
  `detect_extensions` and `detect_folders`. Starship skips a custom module with
  unknown keys or invalid configuration and continues loading the others.

See [community examples](https://github.com/starship/starship/discussions/1252)
for more ideas.

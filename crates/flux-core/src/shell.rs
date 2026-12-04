//! Reading the user's shell history. Pure: the platform layer reads the file, this turns its bytes
//! into a list of commands, newest first, without repeats.

use std::collections::HashSet;

/// How many distinct commands are kept.
const LIMIT: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Zsh,
    Bash,
    Fish,
    Other,
}

/// The shell for the file name of `$SHELL` (`/usr/bin/zsh` or just `zsh`).
pub fn kind_of(shell: &str) -> ShellKind {
    match shell.rsplit('/').next().unwrap_or(shell) {
        "zsh" => ShellKind::Zsh,
        "bash" => ShellKind::Bash,
        "fish" => ShellKind::Fish,
        _ => ShellKind::Other,
    }
}

/// One command of the history and, when the shell recorded it, when it last ran (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub command: String,
    pub at: Option<i64>,
}

/// The user's shell history: the shell's display name (`Zsh`) and its commands, most recent first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct History {
    pub shell: String,
    pub entries: Vec<Entry>,
    /// Seconds the local time zone is ahead of UTC, to show the times as the user knows them.
    pub utc_offset: i64,
}

/// "Zsh", "Bash", "Fish"; any other shell by its file name with a capital letter.
fn display_name(shell: &str) -> String {
    let name = shell.rsplit('/').next().unwrap_or(shell);
    let mut chars = name.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The history of `shell` (the value of `$SHELL`) from the bytes of its history file.
pub fn load(shell: &str, data: &[u8], utc_offset: i64) -> History {
    History { shell: display_name(shell), entries: parse(kind_of(shell), data), utc_offset }
}

/// `2024-06-29 12:29:59`: a Unix time in the user's local time (`utc_offset` seconds from UTC).
pub fn local_time(at: i64, utc_offset: i64) -> String {
    crate::logs::fmt_ts((at + utc_offset) * 1000).replace('T', " ").trim_end_matches('Z').to_string()
}

/// The commands in a history file of `kind`: most recent first, each command once (its latest use), blanks dropped.
pub fn parse(kind: ShellKind, data: &[u8]) -> Vec<Entry> {
    let oldest_first = match kind {
        ShellKind::Zsh => zsh(data),
        ShellKind::Fish => fish(&String::from_utf8_lossy(data)),
        ShellKind::Bash => bash(&String::from_utf8_lossy(data)),
        ShellKind::Other => String::from_utf8_lossy(data).lines().map(|l| (l.to_string(), None)).collect(),
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (cmd, at) in oldest_first.into_iter().rev() {
        let cmd = cmd.trim();
        if !cmd.is_empty() && seen.insert(cmd.to_string()) {
            out.push(Entry { command: cmd.to_string(), at });
            if out.len() == LIMIT {
                break;
            }
        }
    }
    out
}

type Raw = Vec<(String, Option<i64>)>;

/// zsh writes bytes it treats as special as `0x83` followed by the byte xor 32; undo that.
fn unmetafy(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut bytes = data.iter();
    while let Some(&b) = bytes.next() {
        if b == 0x83 {
            if let Some(&next) = bytes.next() {
                out.push(next ^ 32);
            }
        } else {
            out.push(b);
        }
    }
    out
}

/// `: <timestamp>:<duration>;command`, or a plain line; a line ending in `\` continues on the next one.
fn zsh(data: &[u8]) -> Raw {
    let text = String::from_utf8_lossy(&unmetafy(data)).into_owned();
    let mut out: Raw = Vec::new();
    let mut continues = false;
    for line in text.lines() {
        let (body, at) = if continues { (line, None) } else { split_extended_prefix(line) };
        let (body, more) = match body.strip_suffix('\\') {
            Some(b) if !b.ends_with('\\') => (b, true),
            _ => (body, false),
        };
        if continues {
            if let Some((last, _)) = out.last_mut() {
                last.push('\n');
                last.push_str(body);
            }
        } else {
            out.push((body.to_string(), at));
        }
        continues = more;
    }
    out
}

/// Splits `: 1700000000:0;cmd` into the command and its timestamp; any other line is all command.
fn split_extended_prefix(line: &str) -> (&str, Option<i64>) {
    let Some(rest) = line.strip_prefix(": ") else { return (line, None) };
    let Some((meta, cmd)) = rest.split_once(';') else { return (line, None) };
    match meta.split_once(':') {
        Some((ts, dur)) if !dur.is_empty() && dur.bytes().all(|b| b.is_ascii_digit()) && !ts.is_empty() && ts.bytes().all(|b| b.is_ascii_digit()) => (cmd, ts.parse().ok()),
        _ => (line, None),
    }
}

/// One command per line; a `#<digits>` line is the timestamp of the command after it (`HISTTIMEFORMAT`).
fn bash(text: &str) -> Raw {
    let mut out: Raw = Vec::new();
    let mut at = None;
    for line in text.lines() {
        match line.strip_prefix('#').filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())) {
            Some(ts) => at = ts.parse().ok(),
            None => out.push((line.to_string(), at.take())),
        }
    }
    out
}

/// `- cmd: text` entries, each followed by `when: <timestamp>` and maybe `paths:`; `\n` and `\\` are escaped.
fn fish(text: &str) -> Raw {
    let mut out: Raw = Vec::new();
    for line in text.lines() {
        if let Some(cmd) = line.strip_prefix("- cmd: ") {
            out.push((unescape_fish(cmd), None));
        } else if let Some(ts) = line.trim_start().strip_prefix("when: ") {
            if let Some(last) = out.last_mut() {
                last.1 = ts.trim().parse().ok();
            }
        }
    }
    out
}

fn unescape_fish(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmds(kind: ShellKind, s: &str) -> Vec<String> {
        parse(kind, s.as_bytes()).into_iter().map(|e| e.command).collect()
    }

    fn entry(command: &str, at: Option<i64>) -> Entry {
        Entry { command: command.into(), at }
    }

    #[test]
    fn the_shell_is_known_by_the_file_name() {
        assert_eq!(kind_of("/usr/bin/zsh"), ShellKind::Zsh);
        assert_eq!(kind_of("bash"), ShellKind::Bash);
        assert_eq!(kind_of("/usr/bin/fish"), ShellKind::Fish);
        assert_eq!(kind_of("/bin/nu"), ShellKind::Other);
    }

    #[test]
    fn the_history_carries_the_display_name_of_the_shell() {
        assert_eq!(load("/usr/bin/zsh", b"ls\n", 0).shell, "Zsh");
        assert_eq!(load("/bin/bash", b"", 0).shell, "Bash");
        assert_eq!(load("fish", b"", 0).shell, "Fish");
        assert_eq!(load("/usr/bin/nu", b"", 0).shell, "Nu");
        assert_eq!(load("/usr/bin/zsh", b"ls\npwd\n", -3 * 3600).entries.len(), 2);
    }

    #[test]
    fn times_are_shown_in_local_time() {
        assert_eq!(local_time(1_719_664_199, 0), "2024-06-29 12:29:59");
        assert_eq!(local_time(1_719_664_199, -3 * 3600), "2024-06-29 09:29:59");
        assert_eq!(local_time(1_719_664_199, 14 * 3600), "2024-06-30 02:29:59", "the date follows the offset");
    }

    #[test]
    fn zsh_extended_history_is_newest_first_without_repeats_and_keeps_the_latest_time() {
        let text = ": 1700000000:0;ls -la\n: 1700000001:2;git status\n: 1700000002:0;ls -la\n\n: 1700000003:0;   \n";
        assert_eq!(parse(ShellKind::Zsh, text.as_bytes()), [entry("ls -la", Some(1700000002)), entry("git status", Some(1700000001))]);
    }

    #[test]
    fn zsh_plain_lines_have_no_time_and_multiline_commands_are_joined() {
        assert_eq!(parse(ShellKind::Zsh, b"echo a\necho b\n"), [entry("echo b", None), entry("echo a", None)]);
        let text = ": 1:0;for i in 1 2; do\\\n  echo $i\\\ndone\n: 2:0;pwd\n";
        assert_eq!(parse(ShellKind::Zsh, text.as_bytes()), [entry("pwd", Some(2)), entry("for i in 1 2; do\n  echo $i\ndone", Some(1))]);
        assert_eq!(cmds(ShellKind::Zsh, ": 1:0;echo \\\\\n: 2:0;pwd\n"), ["pwd", "echo \\\\"], "an escaped backslash does not continue the line");
    }

    #[test]
    fn zsh_metafied_bytes_are_restored() {
        // Ordinary UTF-8 passes through untouched; only the 0x83 marker and the byte after it are rewritten.
        let mut data = b": 1:0;echo ".to_vec();
        data.extend([0xC3, 0xA9, b'\n']);
        assert_eq!(parse(ShellKind::Zsh, &data), [entry("echo é", Some(1))]);
        assert_eq!(unmetafy(&[0x83, 0x83 ^ 32, b'a']), [0x83, b'a']);
    }

    #[test]
    fn bash_timestamp_lines_belong_to_the_command_after_them() {
        let text = "#1700000000\nls\n#1700000005\ncd /tmp\n# a real comment\nls\n";
        assert_eq!(parse(ShellKind::Bash, text.as_bytes()), [entry("ls", None), entry("# a real comment", None), entry("cd /tmp", Some(1700000005))]);
        assert_eq!(parse(ShellKind::Bash, b"#1700000000\nls\n"), [entry("ls", Some(1700000000))]);
    }

    #[test]
    fn fish_reads_cmd_entries_with_their_time_and_unescapes() {
        let text = "- cmd: ls\n  when: 1700000000\n- cmd: echo a\\nb\n  when: 1700000001\n  paths:\n    - /tmp\n- cmd: echo \\\\n\n  when: 3\n";
        assert_eq!(parse(ShellKind::Fish, text.as_bytes()), [entry("echo \\n", Some(3)), entry("echo a\nb", Some(1700000001)), entry("ls", Some(1700000000))]);
    }

    #[test]
    fn unknown_shells_are_one_command_per_line_and_the_list_is_capped() {
        assert_eq!(cmds(ShellKind::Other, "a\nb\n"), ["b", "a"]);
        let many: String = (0..LIMIT + 50).map(|i| format!("cmd{i}\n")).collect();
        let parsed = cmds(ShellKind::Other, &many);
        assert_eq!(parsed.len(), LIMIT);
        assert_eq!(parsed[0], format!("cmd{}", LIMIT + 49), "the newest are kept");
    }

    #[test]
    fn invalid_utf8_does_not_fail() {
        assert_eq!(parse(ShellKind::Bash, b"ok\n\xff\xfe broken\n").len(), 2);
    }
}

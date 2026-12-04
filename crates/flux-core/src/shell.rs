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

/// The commands in a history file of `kind`: most recent first, each command once (its latest use), blanks dropped.
pub fn parse(kind: ShellKind, data: &[u8]) -> Vec<String> {
    let oldest_first = match kind {
        ShellKind::Zsh => zsh(data),
        ShellKind::Fish => fish(&String::from_utf8_lossy(data)),
        ShellKind::Bash => bash(&String::from_utf8_lossy(data)),
        ShellKind::Other => String::from_utf8_lossy(data).lines().map(String::from).collect(),
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for cmd in oldest_first.into_iter().rev() {
        let cmd = cmd.trim();
        if !cmd.is_empty() && seen.insert(cmd.to_string()) {
            out.push(cmd.to_string());
            if out.len() == LIMIT {
                break;
            }
        }
    }
    out
}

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
fn zsh(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(&unmetafy(data)).into_owned();
    let mut out: Vec<String> = Vec::new();
    let mut continues = false;
    for line in text.lines() {
        let body = if continues { line } else { strip_extended_prefix(line) };
        let (body, more) = match body.strip_suffix('\\') {
            Some(b) if !b.ends_with('\\') => (b, true),
            _ => (body, false),
        };
        if continues {
            if let Some(last) = out.last_mut() {
                last.push('\n');
                last.push_str(body);
            }
        } else {
            out.push(body.to_string());
        }
        continues = more;
    }
    out
}

fn strip_extended_prefix(line: &str) -> &str {
    let Some(rest) = line.strip_prefix(": ") else { return line };
    let Some((meta, cmd)) = rest.split_once(';') else { return line };
    let numeric = meta.split_once(':').is_some_and(|(ts, dur)| !ts.is_empty() && !dur.is_empty() && ts.bytes().chain(dur.bytes()).all(|b| b.is_ascii_digit()));
    if numeric { cmd } else { line }
}

/// One command per line; `#<digits>` lines are timestamps (`HISTTIMEFORMAT`).
fn bash(text: &str) -> Vec<String> {
    text.lines().filter(|l| !(l.len() > 1 && l.starts_with('#') && l[1..].bytes().all(|b| b.is_ascii_digit()))).map(String::from).collect()
}

/// `- cmd: text` entries (followed by `when:` and `paths:` lines); `\n` and `\\` are escaped.
fn fish(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.strip_prefix("- cmd: ")).map(unescape_fish).collect()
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

    fn p(kind: ShellKind, s: &str) -> Vec<String> {
        parse(kind, s.as_bytes())
    }

    #[test]
    fn the_shell_is_known_by_the_file_name() {
        assert_eq!(kind_of("/usr/bin/zsh"), ShellKind::Zsh);
        assert_eq!(kind_of("bash"), ShellKind::Bash);
        assert_eq!(kind_of("/usr/bin/fish"), ShellKind::Fish);
        assert_eq!(kind_of("/bin/nu"), ShellKind::Other);
    }

    #[test]
    fn zsh_extended_history_is_newest_first_without_repeats() {
        let text = ": 1700000000:0;ls -la\n: 1700000001:2;git status\n: 1700000002:0;ls -la\n\n: 1700000003:0;   \n";
        assert_eq!(p(ShellKind::Zsh, text), ["ls -la", "git status"]);
    }

    #[test]
    fn zsh_plain_lines_and_multiline_commands() {
        assert_eq!(p(ShellKind::Zsh, "echo a\necho b\n"), ["echo b", "echo a"]);
        let text = ": 1:0;for i in 1 2; do\\\n  echo $i\\\ndone\n: 2:0;pwd\n";
        assert_eq!(p(ShellKind::Zsh, text), ["pwd", "for i in 1 2; do\n  echo $i\ndone"]);
        assert_eq!(p(ShellKind::Zsh, ": 1:0;echo \\\\\n: 2:0;pwd\n"), ["pwd", "echo \\\\"], "an escaped backslash does not continue the line");
    }

    #[test]
    fn zsh_metafied_bytes_are_restored() {
        // Ordinary UTF-8 passes through untouched; only the 0x83 marker and the byte after it are rewritten.
        let mut data = b": 1:0;echo ".to_vec();
        data.extend([0xC3, 0xA9, b'\n']);
        assert_eq!(parse(ShellKind::Zsh, &data), ["echo é"]);
        assert_eq!(unmetafy(&[0x83, 0x83 ^ 32, b'a']), [0x83, b'a']);
    }

    #[test]
    fn bash_skips_timestamp_lines() {
        assert_eq!(p(ShellKind::Bash, "#1700000000\nls\n#1700000005\ncd /tmp\n# a real comment\nls\n"), ["ls", "# a real comment", "cd /tmp"]);
    }

    #[test]
    fn fish_reads_cmd_entries_and_unescapes() {
        let text = "- cmd: ls\n  when: 1700000000\n- cmd: echo a\\nb\n  when: 1700000001\n  paths:\n    - /tmp\n- cmd: echo \\\\n\n  when: 3\n";
        assert_eq!(p(ShellKind::Fish, text), ["echo \\n", "echo a\nb", "ls"]);
    }

    #[test]
    fn unknown_shells_are_one_command_per_line_and_the_list_is_capped() {
        assert_eq!(p(ShellKind::Other, "a\nb\n"), ["b", "a"]);
        let many: String = (0..LIMIT + 50).map(|i| format!("cmd{i}\n")).collect();
        let parsed = p(ShellKind::Other, &many);
        assert_eq!(parsed.len(), LIMIT);
        assert_eq!(parsed[0], format!("cmd{}", LIMIT + 49), "the newest are kept");
    }

    #[test]
    fn invalid_utf8_does_not_fail() {
        assert_eq!(parse(ShellKind::Bash, b"ok\n\xff\xfe broken\n").len(), 2);
    }
}

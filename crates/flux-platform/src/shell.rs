//! The user's shell: its history file and running a command with it.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use flux_api::ShellOutput;

/// A command still running after this long is stopped.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Output kept per stream; the rest is read and thrown away so the command never blocks on a full pipe.
const MAX_BYTES: u64 = 256 * 1024;

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// `$SHELL`, or `/bin/sh` when it is not set.
fn shell() -> String {
    var("SHELL").unwrap_or_else(|| "/bin/sh".into())
}

/// Where the history of the shell named `kind` (the file name of `$SHELL`) lives.
fn history_path(kind: &str) -> Option<PathBuf> {
    let home = var("HOME").map(PathBuf::from);
    let histfile = var("HISTFILE").map(PathBuf::from);
    match kind {
        "zsh" => histfile.or_else(|| home.map(|h| h.join(".zsh_history"))),
        "bash" => histfile.or_else(|| home.map(|h| h.join(".bash_history"))),
        "fish" => {
            let data = var("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".local/share")))?;
            Some(data.join("fish/fish_history"))
        }
        _ => None,
    }
}

/// The history file of the user's shell: the shell's name (`zsh`, `bash`, `fish`…) and the raw bytes
/// (empty when there is no file). Parsing is up to the caller (`flux_core::shell`).
pub fn read_history() -> (String, Vec<u8>) {
    let shell = shell();
    let name = shell.rsplit('/').next().unwrap_or(&shell).to_string();
    let data = history_path(&name).and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    (name, data)
}

/// `struct tm` of glibc and musl on Linux.
#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: *const u8,
}

unsafe extern "C" {
    fn tzset();
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}

/// Seconds the local time zone is ahead of UTC right now (negative to the west), 0 if it cannot be told.
/// The history is shown in local time; there is no time zone database in the launcher.
pub fn utc_offset_secs() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    // SAFETY: `tm` is a valid, writable `struct tm`; `localtime_r` only writes into it.
    unsafe {
        tzset();
        if localtime_r(&now, &mut tm).is_null() { 0 } else { tm.gmtoff }
    }
}

/// Runs `command` with the user's shell, detached from the launcher. Not interactive (`-c`): an interactive
/// shell loads the whole rc file first (~700 ms with oh-my-zsh), so aliases and functions defined there are not available.
pub fn run(command: &str) -> Result<(), String> {
    run_args(command, &[])
}

/// [`run`] with positional parameters: the script reads `args` as `$1`, `$2`… They are never pasted into the
/// command text, so a value like `; rm -rf ~` is data, not a second command.
pub fn run_args(command: &str, args: &[String]) -> Result<(), String> {
    let shell = shell();
    let mut cmd = shell_command(&shell, command, args);
    cmd.stdin(Stdio::null());
    crate::apps::spawn_detached(cmd).map_err(|e| format!("cannot run with {shell}: {e}"))
}

/// Runs `command` with the user's shell and waits for it (at most 30 s), keeping what it printed.
/// Not interactive: stdin is empty. A command that cannot be started is reported in the output.
pub fn run_captured(command: &str) -> ShellOutput {
    run_with(&shell(), command, &[], TIMEOUT)
}

/// [`run_captured`] with positional parameters (see [`run_args`]).
pub fn run_captured_args(command: &str, args: &[String]) -> ShellOutput {
    run_with(&shell(), command, args, TIMEOUT)
}

/// `shell -c command flux arg1 arg2…`: `$0` is `flux`, the values are `$1`…; `FLUX=1` lets an rc file tell.
fn shell_command(shell: &str, command: &str, args: &[String]) -> Command {
    let mut cmd = Command::new(shell);
    cmd.args(["-c", command, "flux"]).args(args).env("FLUX", "1");
    if let Some(home) = var("HOME") {
        cmd.current_dir(home);
    }
    cmd
}

fn run_with(shell: &str, command: &str, args: &[String], timeout: Duration) -> ShellOutput {
    let mut cmd = shell_command(shell, command, args);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::apps::detach_session(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return ShellOutput { text: format!("cannot run with {shell}: {e}"), code: None, timed_out: false, truncated: false },
    };
    let out = child.stdout.take().map(|p| std::thread::spawn(move || read_capped(p)));
    let err = child.stderr.take().map(|p| std::thread::spawn(move || read_capped(p)));
    let started = Instant::now();
    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (Some(status), false),
            Ok(None) if started.elapsed() >= timeout => {
                // Kill the whole session: the shell may have started children that keep the pipes open.
                // SAFETY: plain signal to the process group of a child we started with `setsid`.
                unsafe { kill(-(child.id() as i32), 9) };
                let _ = child.kill();
                break (child.wait().ok(), true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break (None, false),
        }
    };
    let join = |h: Option<std::thread::JoinHandle<(Vec<u8>, bool)>>| h.and_then(|h| h.join().ok()).unwrap_or_default();
    let ((stdout, cut_out), (stderr, cut_err)) = (join(out), join(err));
    let (stdout, stderr) = (String::from_utf8_lossy(&stdout).into_owned(), String::from_utf8_lossy(&stderr).into_owned());
    let mut text = stdout;
    if !text.is_empty() && !text.ends_with('\n') && !stderr.is_empty() {
        text.push('\n');
    }
    text.push_str(&stderr);
    ShellOutput { text: text.trim_end_matches('\n').to_string(), code: status.and_then(|s| s.code()), timed_out, truncated: cut_out || cut_err }
}

/// Reads a pipe to its end, keeping the first `MAX_BYTES`; says whether it had more.
fn read_capped(mut pipe: impl Read) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let _ = (&mut pipe).take(MAX_BYTES).read_to_end(&mut kept);
    let more = std::io::copy(&mut pipe, &mut std::io::sink()).map(|n| n > 0).unwrap_or(false);
    (kept, more)
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shell_has_its_own_history_file() {
        // Only the HISTFILE-less defaults are checked, from a known HOME.
        let home = PathBuf::from(var("HOME").unwrap_or_else(|| "/home/x".into()));
        if var("HISTFILE").is_none() {
            assert_eq!(history_path("zsh"), Some(home.join(".zsh_history")));
            assert_eq!(history_path("bash"), Some(home.join(".bash_history")));
        }
        assert!(history_path("fish").is_some_and(|p| p.ends_with("fish/fish_history")));
        assert_eq!(history_path("nu"), None);
    }

    #[test]
    fn the_utc_offset_is_a_real_time_zone_offset() {
        let offset = utc_offset_secs();
        assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
        assert_eq!(offset % 900, 0, "time zones are whole quarters of an hour");
    }

    fn run(command: &str, timeout_ms: u64) -> ShellOutput {
        run_with("/bin/sh", command, &[], Duration::from_millis(timeout_ms))
    }

    #[test]
    fn arguments_are_positional_parameters_never_shell_syntax() {
        let args = ["; echo pwned".to_string(), "$(echo nope) `x`".to_string()];
        let o = run_with("/bin/sh", r#"printf '%s|%s|%s|%s' "$0" "$1" "$2" "$FLUX""#, &args, Duration::from_secs(5));
        assert_eq!(o.text, "flux|; echo pwned|$(echo nope) `x`|1");
        let o = run_with("/bin/sh", "echo \"$#\"", &["".to_string(), "b".to_string()], Duration::from_secs(5));
        assert_eq!(o.text, "2", "an empty value still takes its place");
    }

    #[test]
    fn output_is_stdout_then_stderr_with_the_exit_code() {
        let o = run("echo out; echo err >&2; exit 3", 5000);
        assert_eq!((o.text.as_str(), o.code, o.timed_out, o.truncated), ("out\nerr", Some(3), false, false));
        let o = run("printf 'no newline'; echo bad >&2", 5000);
        assert_eq!(o.text, "no newline\nbad");
        let o = run("true", 5000);
        assert_eq!((o.text.as_str(), o.code), ("", Some(0)));
    }

    #[test]
    fn a_command_that_runs_too_long_is_stopped_with_its_children() {
        let started = Instant::now();
        let o = run("echo before; sleep 30 & sleep 30", 200);
        assert!(o.timed_out && o.code.is_none());
        assert_eq!(o.text, "before");
        assert!(started.elapsed() < Duration::from_secs(5), "the group was killed, the pipes closed");
    }

    #[test]
    fn huge_output_is_cut_and_a_missing_shell_is_reported() {
        let o = run("head -c 400000 /dev/zero | tr '\\0' x", 10_000);
        assert!(o.truncated && o.text.len() as u64 == MAX_BYTES);
        let o = run_with("/nonexistent/shell", "true", &[], Duration::from_secs(1));
        assert!(o.code.is_none() && o.text.starts_with("cannot run with /nonexistent/shell"));
    }
}

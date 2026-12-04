//! Watching the Wayland clipboard for the clipboard history, and putting entries back on it.
//!
//! The launcher's own window only sees the clipboard while it has focus, so the daemon watches it with
//! `wl-paste --watch` (wl-clipboard), which works with any compositor that has the data-control protocol
//! (Hyprland, sway, KDE…). Without wl-clipboard the history stays empty and a warning is logged.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use async_channel::Sender;
use flux_api::ClipCapture;

/// Text longer than this is not kept; images bigger than [`MAX_IMAGE`] either.
const MAX_TEXT: usize = 1024 * 1024;
const MAX_IMAGE: usize = 25 * 1024 * 1024;

/// Starts watching on a background thread; each thing copied is sent on `tx`. Images are saved in `images_dir`.
pub fn watch(images_dir: PathBuf, tx: Sender<ClipCapture>) {
    std::thread::Builder::new()
        .name("flux-clipboard".into())
        .spawn(move || {
            if let Err(e) = run(&images_dir, &tx) {
                log::warn!("clipboard history unavailable ({e}). Install wl-clipboard to record what you copy.");
            }
        })
        .expect("spawn clipboard thread");
}

fn run(images_dir: &Path, tx: &Sender<ClipCapture>) -> Result<(), String> {
    std::fs::create_dir_all(images_dir).map_err(|e| format!("cannot create {}: {e}", images_dir.display()))?;
    // `echo` runs once per change (and once at start); its line is only a tick, the content is read below.
    let mut child = Command::new("wl-paste")
        .args(["--watch", "echo"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run wl-paste: {e}"))?;
    let out = child.stdout.take().ok_or("no output from wl-paste")?;
    for line in BufReader::new(out).lines() {
        if line.is_err() {
            break;
        }
        if let Some(capture) = capture(images_dir) {
            if tx.send_blocking(capture).is_err() {
                break; // the daemon is gone
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("wl-paste stopped".into())
}

/// What a copy offers, in the order the history prefers it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pick {
    Files,
    Image(String),
    Text(String),
}

/// The type to read from the MIME types the source offers, or `None` for nothing worth keeping
/// (nothing offered, or a password manager marked it secret).
fn pick(types: &[&str]) -> Option<Pick> {
    if types.iter().any(|t| t.eq_ignore_ascii_case("x-kde-passwordManagerHint")) {
        return None;
    }
    if types.contains(&"text/uri-list") {
        return Some(Pick::Files);
    }
    if types.contains(&"image/png") {
        return Some(Pick::Image("image/png".into()));
    }
    if let Some(t) = types.iter().find(|t| t.starts_with("image/")) {
        return Some(Pick::Image((*t).into()));
    }
    ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT"].iter().find(|t| types.contains(t)).map(|t| Pick::Text((*t).into()))
}

fn paste(mime: &str) -> Option<Vec<u8>> {
    let out = Command::new("wl-paste").args(["--no-newline", "--type", mime]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn capture(images_dir: &Path) -> Option<ClipCapture> {
    let listed = Command::new("wl-paste").arg("--list-types").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let types: Vec<&str> = listed.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let (kind, content, hash, info) = match pick(&types)? {
        Pick::Files => {
            let data = paste("text/uri-list")?;
            let list = String::from_utf8(data).ok()?.replace("\r\n", "\n");
            let list = list.trim().to_string();
            if list.is_empty() {
                return None;
            }
            ("files", list.clone(), hash(list.as_bytes()), String::new())
        }
        Pick::Image(mime) => {
            let data = paste(&mime)?;
            if data.is_empty() || data.len() > MAX_IMAGE {
                return None;
            }
            let hash = hash(&data);
            let path = images_dir.join(format!("{hash}.{}", extension(&mime)));
            if !path.exists() {
                std::fs::write(&path, &data).ok()?;
            }
            let info = png_size(&data).map(|(w, h)| format!("{w}\u{d7}{h}")).unwrap_or_default();
            ("image", path.to_string_lossy().into_owned(), hash, info)
        }
        Pick::Text(mime) => {
            let data = paste(&mime)?;
            if data.len() > MAX_TEXT {
                return None;
            }
            let text = String::from_utf8(data).ok()?;
            if text.trim().is_empty() {
                return None;
            }
            ("text", text.clone(), hash(text.as_bytes()), String::new())
        }
    };
    Some(ClipCapture { kind: kind.into(), content, hash, info, app: focused_app() })
}

/// FNV-1a, 64 bits, in hex: stable between runs (unlike `DefaultHasher`) and enough to tell copies apart.
fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn extension(mime: &str) -> &str {
    match mime {
        "image/jpeg" => "jpg",
        other => other.strip_prefix("image/").unwrap_or("img"),
    }
}

fn mime_of(path: &str) -> &'static str {
    match path.rsplit('.').next().map(str::to_lowercase).as_deref() {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        _ => "image/png",
    }
}

/// Width and height from the header of a PNG.
fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if data.len() < 24 || !data.starts_with(SIGNATURE) || &data[12..16] != b"IHDR" {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
    Some((be(16), be(20)))
}

/// The window class that has focus (Hyprland), which is where the copy most likely came from. Empty if unknown.
fn focused_app() -> String {
    let Ok(out) = Command::new("hyprctl").args(["activewindow", "-j"]).stdin(Stdio::null()).stderr(Stdio::null()).output() else { return String::new() };
    window_class(&String::from_utf8_lossy(&out.stdout))
}

fn window_class(json: &str) -> String {
    let Some(i) = json.find("\"class\"") else { return String::new() };
    let rest = &json[i + 7..];
    let Some(start) = rest.find('"') else { return String::new() };
    let rest = &rest[start + 1..];
    rest.find('"').map(|end| rest[..end].to_string()).unwrap_or_default()
}

/// Puts a clipboard-history entry that is not plain text back on the clipboard: `kind` is `image` (`content` is the
/// saved file) or `files` (`content` is the `text/uri-list`). `wl-copy` keeps serving it in the background.
pub fn copy(kind: &str, content: &str) -> Result<(), String> {
    let (mime, data) = match kind {
        "image" => (mime_of(content), std::fs::read(content).map_err(|e| format!("cannot read {content}: {e}"))?),
        _ => ("text/uri-list", content.as_bytes().to_vec()),
    };
    let mut child = Command::new("wl-copy").args(["--type", mime]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot run wl-copy: {e}"))?;
    child.stdin.take().ok_or("no stdin")?.write_all(&data).map_err(|e| e.to_string())?;
    // wl-copy forks to serve the selection once it has read everything; this returns quickly.
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// Deletes saved images the history no longer needs. Missing files are fine.
pub fn remove_files(paths: &[String]) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(p) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("cannot delete {p}: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preferred_type_is_files_then_images_then_text() {
        assert_eq!(pick(&["text/plain", "text/uri-list", "image/png"]), Some(Pick::Files));
        assert_eq!(pick(&["text/html", "image/jpeg", "image/png"]), Some(Pick::Image("image/png".into())));
        assert_eq!(pick(&["image/webp", "text/plain"]), Some(Pick::Image("image/webp".into())));
        assert_eq!(pick(&["text/html", "text/plain;charset=utf-8", "text/plain"]), Some(Pick::Text("text/plain;charset=utf-8".into())));
        assert_eq!(pick(&["UTF8_STRING", "TARGETS"]), Some(Pick::Text("UTF8_STRING".into())));
        assert_eq!(pick(&["text/html"]), None);
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn what_a_password_manager_marks_secret_is_not_kept() {
        assert_eq!(pick(&["text/plain", "x-kde-passwordManagerHint"]), None);
    }

    #[test]
    fn the_hash_is_stable_and_tells_contents_apart() {
        assert_eq!(hash(b""), "cbf29ce484222325");
        assert_eq!(hash(b"a"), "af63dc4c8601ec8c");
        assert_ne!(hash(b"a"), hash(b"b"));
    }

    #[test]
    fn a_png_header_gives_the_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(756u32.to_be_bytes());
        png.extend(133u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((756, 133)));
        assert_eq!(png_size(b"not a png at all, really not one"), None);
        assert_eq!(png_size(&png[..10]), None);
    }

    #[test]
    fn the_window_class_comes_out_of_hyprctl_json() {
        assert_eq!(window_class("{\n    \"address\": \"0x1\",\n    \"class\": \"firefox\",\n    \"title\": \"x\"\n}"), "firefox");
        assert_eq!(window_class("{}"), "");
        assert_eq!(window_class(""), "");
    }

    #[test]
    fn extensions_and_mime_types_round_trip() {
        assert_eq!(extension("image/jpeg"), "jpg");
        assert_eq!(extension("image/png"), "png");
        assert_eq!(mime_of("/a/b.JPG"), "image/jpeg");
        assert_eq!(mime_of("/a/b.png"), "image/png");
    }
}

//! What the clipboard history knows about an entry. Pure: the platform layer watches the clipboard and
//! saves images, the database keeps the rows; this classifies them and works out how to show them.

/// What an entry is, which decides its icon and detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Link,
    /// A single e-mail address.
    Email,
    /// A colour written as `#RGB` or `#RRGGBB`.
    Color,
    Image,
    Files,
}

impl ClipKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ClipKind::Text => "text",
            ClipKind::Link => "link",
            ClipKind::Email => "email",
            ClipKind::Color => "color",
            ClipKind::Image => "image",
            ClipKind::Files => "files",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "link" => ClipKind::Link,
            "email" => ClipKind::Email,
            "color" => ClipKind::Color,
            "image" => ClipKind::Image,
            "files" => ClipKind::Files,
            _ => ClipKind::Text,
        }
    }

    /// Whether the content is text a link or a search can use.
    pub fn is_text(self) -> bool {
        matches!(self, ClipKind::Text | ClipKind::Link | ClipKind::Email | ClipKind::Color)
    }

    /// "Text", "Link"… as the detail names it.
    pub fn label(self) -> &'static str {
        match self {
            ClipKind::Text => "Text",
            ClipKind::Link => "Link",
            ClipKind::Email => "Email",
            ClipKind::Color => "Color",
            ClipKind::Image => "Image",
            ClipKind::Files => "Files",
        }
    }
}

/// One entry of the history. Times are microseconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    pub id: i64,
    pub kind: ClipKind,
    /// The text; the path of the saved PNG; or the `text/uri-list` of the files.
    pub content: String,
    pub hash: String,
    /// Image dimensions such as `756×133`; empty when unknown.
    pub info: String,
    /// The application focused when it was copied; empty when unknown.
    pub app: String,
    pub times: i64,
    pub first_at: i64,
    pub used_at: i64,
}

/// The kind of a capture: the watcher says `text`, `image` or `files`; text is told apart further.
pub fn classify(kind: &str, content: &str) -> ClipKind {
    match kind {
        "image" => ClipKind::Image,
        "files" => ClipKind::Files,
        _ if color(content).is_some() => ClipKind::Color,
        _ if is_email(content) => ClipKind::Email,
        _ if is_link(content) => ClipKind::Link,
        _ => ClipKind::Text,
    }
}

/// `#RRGGBB` (upper case) for text that is just a colour, `#RGB` included.
pub fn color(text: &str) -> Option<String> {
    let t = text.trim();
    let hex = t.strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => Some(format!("#{}", hex.to_uppercase())),
        3 => Some(format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>().to_uppercase())),
        _ => None,
    }
}

/// Text that is only an e-mail address (`name@host.tld`); `mailto:` links are links.
pub fn is_email(text: &str) -> bool {
    let t = text.trim();
    let Some((local, domain)) = t.split_once('@') else { return false };
    let local_ok = !local.is_empty() && local.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c));
    let labels: Vec<&str> = domain.split('.').collect();
    let domain_ok = labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && labels.last().is_some_and(|tld| tld.len() >= 2);
    local_ok && domain_ok
}

/// Text that is only a web or mail link.
pub fn is_link(text: &str) -> bool {
    let t = text.trim();
    !t.contains(char::is_whitespace) && ["http://", "https://", "mailto:", "ftp://"].iter().any(|p| t.len() > p.len() && t.starts_with(p))
}

/// The paths in a `text/uri-list` (`file:///home/me/a%20b.png` -> `/home/me/a b.png`); comments and non-file URIs dropped.
pub fn paths(uri_list: &str) -> Vec<String> {
    uri_list.lines().filter_map(|l| l.trim().strip_prefix("file://")).map(|p| percent_decode(p.strip_prefix("localhost").unwrap_or(p))).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).and_then(|c| hex(*c)), b.get(i + 2).and_then(|c| hex(*c))) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The last component of a path.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// The text shown for a row: the first non-blank line of text (cut), the link, the colour, `Image (756×133)`, or the file name(s).
pub fn title(e: &ClipEntry) -> String {
    match e.kind {
        ClipKind::Image => {
            if e.info.is_empty() {
                "Image".into()
            } else {
                format!("Image ({})", e.info)
            }
        }
        ClipKind::Files => {
            let paths = paths(&e.content);
            match paths.as_slice() {
                [] => "Files".into(),
                [one] => file_name(one).to_string(),
                [first, rest @ ..] => format!("{} and {} more", file_name(first), rest.len()),
            }
        }
        ClipKind::Color => color(&e.content).unwrap_or_else(|| e.content.trim().to_string()),
        ClipKind::Text | ClipKind::Link | ClipKind::Email => {
            let line = e.content.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            const MAX: usize = 200;
            if line.chars().count() > MAX { format!("{}\u{2026}", line.chars().take(MAX).collect::<String>()) } else { line.to_string() }
        }
    }
}

/// What the search looks at for an entry.
pub fn haystack(e: &ClipEntry) -> String {
    match e.kind {
        ClipKind::Image => format!("image {}", e.info),
        ClipKind::Files => paths(&e.content).join(" "),
        _ => e.content.clone(),
    }
}

/// A `text/uri-list` entry's first path extension as a content-type name (`PNG image`), or "File".
pub fn file_type(path: &str) -> String {
    match path.rsplit_once('.').map(|(_, e)| e.to_lowercase()) {
        Some(e) if ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"].contains(&e.as_str()) => format!("{} image", e.to_uppercase()),
        Some(e) if !e.is_empty() && e.len() <= 5 && !path.ends_with('/') => format!("{} file", e.to_uppercase()),
        _ if path.ends_with('/') => "Folder".into(),
        _ => "File".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: ClipKind, content: &str, info: &str) -> ClipEntry {
        ClipEntry { id: 1, kind, content: content.into(), hash: "h".into(), info: info.into(), app: String::new(), times: 1, first_at: 0, used_at: 0 }
    }

    #[test]
    fn text_is_told_apart_into_colors_links_and_plain_text() {
        assert_eq!(classify("text", "#ff6363"), ClipKind::Color);
        assert_eq!(classify("text", " #FFF "), ClipKind::Color);
        assert_eq!(classify("text", "#ff63"), ClipKind::Text, "four digits is not a colour");
        assert_eq!(classify("text", "#heading"), ClipKind::Text);
        assert_eq!(classify("text", "https://example.com/a?b=1"), ClipKind::Link);
        assert_eq!(classify("text", "see https://example.com"), ClipKind::Text, "a sentence is text");
        assert_eq!(classify("text", "https://"), ClipKind::Text);
        assert_eq!(classify("text", " me.name+tag@sub.example.com "), ClipKind::Email);
        assert_eq!(classify("text", "mailto:me@example.com"), ClipKind::Link, "a mailto: link is a link");
        for not in ["me@example", "@example.com", "me@.com", "me@example.c", "me @example.com", "a@b@example.com", "me@exa_mple.com"] {
            assert_eq!(classify("text", not), ClipKind::Text, "{not}");
        }
        assert_eq!(classify("image", "/x.png"), ClipKind::Image);
        assert_eq!(classify("files", "file:///a"), ClipKind::Files);
        assert_eq!(color("#fa0").as_deref(), Some("#FFAA00"));
    }

    #[test]
    fn a_uri_list_becomes_decoded_paths() {
        let list = "# comment\nfile:///home/me/a%20b.png\r\nfile://localhost/tmp/c\nhttps://x.org\n";
        assert_eq!(paths(list), ["/home/me/a b.png", "/tmp/c"]);
        assert_eq!(percent_decode("100%"), "100%", "a stray percent stays");
        assert_eq!(percent_decode("%C3%A9"), "\u{e9}");
    }

    #[test]
    fn titles_say_what_the_entry_is() {
        assert_eq!(title(&entry(ClipKind::Text, "\n  first\nsecond", "")), "first");
        assert_eq!(title(&entry(ClipKind::Text, &"x".repeat(300), "")).chars().count(), 201);
        assert_eq!(title(&entry(ClipKind::Image, "/c/1.png", "756\u{d7}133")), "Image (756\u{d7}133)");
        assert_eq!(title(&entry(ClipKind::Image, "/c/1.png", "")), "Image");
        assert_eq!(title(&entry(ClipKind::Color, "#ff6363", "")), "#FF6363");
        assert_eq!(title(&entry(ClipKind::Files, "file:///a/b.txt", "")), "b.txt");
        assert_eq!(title(&entry(ClipKind::Files, "file:///a/b.txt\nfile:///a/c.txt\nfile:///a/d", "")), "b.txt and 2 more");
    }

    #[test]
    fn the_file_type_comes_from_the_extension() {
        assert_eq!(file_type("/a/b.JPG"), "JPG image");
        assert_eq!(file_type("/a/b.rs"), "RS file");
        assert_eq!(file_type("/a/dir/"), "Folder");
        assert_eq!(file_type("/a/Makefile"), "File");
    }
}

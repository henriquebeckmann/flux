//! Snippets: reusable text, one Markdown file each in the snippets folder, so they can be written in any editor and
//! kept in git. The file is the snippet's identity (`snippet:<file name>`); renaming it outside is a delete plus a create.
//!
//! ```markdown
//! ---
//! name: "Meeting Notes"
//! keyword: "!notes"
//! ---
//! The text, with placeholders ({date}, {clipboard}, {argument name="Who"}…, see `crate::template`).
//! ```
//!
//! The frontmatter is optional: without it the whole file is the text and the name comes from the file name.

use std::path::Path;

/// Prefix of the command ids of snippets (`snippet:meeting-notes.md`).
pub const ID_PREFIX: &str = "snippet:";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snippet {
    /// The file name in the snippets folder (`meeting-notes.md`).
    pub file: String,
    pub name: String,
    /// What to type to find it fast; empty when it has none.
    pub keyword: String,
    pub text: String,
}

impl Snippet {
    pub fn command_id(&self) -> String {
        format!("{ID_PREFIX}{}", self.file)
    }
}

pub fn file_of(command_id: &str) -> Option<&str> {
    command_id.strip_prefix(ID_PREFIX).filter(|f| !f.is_empty())
}

/// Reads one file. `Err` says what is wrong with its frontmatter.
pub fn parse(file: &str, contents: &str) -> Result<Snippet, String> {
    let fallback_name = file.strip_suffix(".md").unwrap_or(file).replace(['-', '_'], " ");
    let mut lines = contents.split_inclusive('\n');
    let opens = lines.clone().next().is_some_and(|l| l.trim_end_matches(['\r', '\n']) == "---");
    if !opens {
        return Ok(Snippet { file: file.into(), name: fallback_name, keyword: String::new(), text: contents.into() });
    }
    lines.next();
    let (mut name, mut keyword) = (None, None);
    let mut consumed = contents.find('\n').map_or(contents.len(), |i| i + 1);
    let mut closed = false;
    for line in lines {
        consumed += line.len();
        let l = line.trim_end_matches(['\r', '\n']);
        if l == "---" {
            closed = true;
            break;
        }
        if l.trim().is_empty() {
            continue;
        }
        let (key, value) = l.split_once(':').ok_or_else(|| format!("{file}: \"{l}\" is not `key: value`"))?;
        let value = unquote(value.trim()).ok_or_else(|| format!("{file}: bad value for {}", key.trim()))?;
        match key.trim().to_ascii_lowercase().as_str() {
            "name" => name = Some(value),
            "keyword" => keyword = Some(value),
            other => return Err(format!("{file}: unknown key \"{other}\" (name and keyword are known)")),
        }
    }
    if !closed {
        return Err(format!("{file}: the frontmatter has no closing ---"));
    }
    let name = name.filter(|n| !n.trim().is_empty()).unwrap_or(fallback_name);
    Ok(Snippet { file: file.into(), name, keyword: keyword.unwrap_or_default(), text: contents[consumed.min(contents.len())..].into() })
}

/// `"a \"b\""` → `a "b"`; a bare value is taken as is.
fn unquote(v: &str) -> Option<String> {
    let Some(inner) = v.strip_prefix('"') else { return Some(v.to_string()) };
    let inner = inner.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                c @ ('"' | '\\') => out.push(c),
                _ => return None,
            },
            '"' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

fn quote(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t"))
}

/// The file's contents for `s`.
pub fn serialize(s: &Snippet) -> String {
    let mut out = format!("---\nname: {}\n", quote(&s.name));
    if !s.keyword.is_empty() {
        out.push_str(&format!("keyword: {}\n", quote(&s.keyword)));
    }
    out.push_str("---\n");
    out.push_str(&s.text);
    out
}

/// A file name for a new snippet called `name` that no file in `taken` has: `meeting-notes.md`, `meeting-notes-2.md`…
pub fn new_file_name(name: &str, taken: &[String]) -> String {
    let mut slug = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "snippet" } else { slug };
    let free = |f: &String| !taken.iter().any(|t| t.eq_ignore_ascii_case(f));
    std::iter::once(format!("{slug}.md")).chain((2..).map(|n| format!("{slug}-{n}.md"))).find(free).expect("an unbounded range always has a free name")
}

/// Checks what the user typed in the form; `file` is the snippet being edited (or `None`).
pub fn validate(name: &str, keyword: &str, text: &str, file: Option<&str>, others: &[Snippet]) -> Result<Snippet, String> {
    let (name, keyword) = (name.trim(), keyword.trim());
    if name.is_empty() {
        return Err("Name is required".into());
    }
    if text.trim().is_empty() {
        return Err("Text is required".into());
    }
    if keyword.contains(char::is_whitespace) {
        return Err("Keyword cannot contain spaces".into());
    }
    if !keyword.is_empty() && others.iter().any(|s| Some(s.file.as_str()) != file && s.keyword.eq_ignore_ascii_case(keyword)) {
        return Err(format!("Keyword \"{keyword}\" is already used by another snippet"));
    }
    let file = file.map(String::from).unwrap_or_else(|| new_file_name(name, &others.iter().map(|s| s.file.clone()).collect::<Vec<_>>()));
    Ok(Snippet { file, name: name.into(), keyword: keyword.into(), text: text.into() })
}

/// Every `.md` file of `dir` (made when missing), sorted by name. Files that cannot be read or parsed are reported in
/// the second list and skipped.
pub fn load(dir: &Path) -> (Vec<Snippet>, Vec<String>) {
    let _ = std::fs::create_dir_all(dir);
    let (mut ok, mut errors) = (vec![], vec![]);
    let Ok(entries) = std::fs::read_dir(dir) else { return (ok, errors) };
    for e in entries.flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if !file.ends_with(".md") || file.starts_with('.') || !e.path().is_file() {
            continue;
        }
        match std::fs::read_to_string(e.path()).map_err(|err| format!("{file}: {err}")).and_then(|c| parse(&file, &c)) {
            Ok(s) => ok.push(s),
            Err(err) => errors.push(err),
        }
    }
    ok.sort_by_key(|s| s.name.to_lowercase());
    (ok, errors)
}

pub fn save(dir: &Path, s: &Snippet) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&s.file), serialize(s)).map_err(|e| format!("cannot save {}: {e}", s.file))
}

pub fn delete(dir: &Path, file: &str) -> Result<(), String> {
    match std::fs::remove_file(dir.join(file)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("cannot delete {file}: {e}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_is_read_and_written_back_the_same() {
        let s = Snippet { file: "a.md".into(), name: "Say \"hi\"".into(), keyword: "!hi".into(), text: "Hello {argument name=\"Who\"},\n\n---\nbye\n".into() };
        let text = serialize(&s);
        assert!(text.starts_with("---\nname: \"Say \\\"hi\\\"\"\nkeyword: \"!hi\"\n---\nHello"));
        assert_eq!(parse("a.md", &text), Ok(s), "a later --- belongs to the text");
    }

    #[test]
    fn a_file_without_frontmatter_is_all_text_named_after_the_file() {
        let s = parse("meeting-notes.md", "---not frontmatter\nbody").unwrap();
        assert_eq!((s.name.as_str(), s.keyword.as_str(), s.text.as_str()), ("meeting notes", "", "---not frontmatter\nbody"));
        let s = parse("x.md", "---\nkeyword: bare\n---\ntext").unwrap();
        assert_eq!((s.name.as_str(), s.keyword.as_str(), s.text.as_str()), ("x", "bare", "text"), "bare values and a missing name");
    }

    #[test]
    fn broken_frontmatter_says_what_is_wrong() {
        assert!(parse("a.md", "---\nname: \"x\"\n").unwrap_err().contains("closing"));
        assert!(parse("a.md", "---\nname: \"x\"\ntext").unwrap_err().contains("key: value"));
        assert!(parse("a.md", "---\ncolor: red\n---\n").unwrap_err().contains("unknown key"));
        assert!(parse("a.md", "---\nname: \"x\\q\"\n---\n").unwrap_err().contains("bad value"));
    }

    #[test]
    fn new_file_names_are_slugs_never_reused() {
        let taken = vec!["meeting-notes.md".to_string(), "Meeting-Notes-2.md".to_string()];
        assert_eq!(new_file_name("Meeting Notes!", &taken), "meeting-notes-3.md");
        assert_eq!(new_file_name("Café com leite", &[]), "café-com-leite.md");
        assert_eq!(new_file_name("  ?? ", &[]), "snippet.md");
    }

    #[test]
    fn validation() {
        let others = [Snippet { file: "a.md".into(), name: "A".into(), keyword: "!a".into(), text: "x".into() }];
        assert_eq!(validate(" Sig ", "", "Best,\nMe", None, &others).unwrap().file, "sig.md");
        assert!(validate("", "", "x", None, &others).is_err());
        assert!(validate("B", "", "  ", None, &others).is_err());
        assert!(validate("B", "a b", "x", None, &others).is_err());
        assert!(validate("B", "!A", "x", None, &others).is_err(), "keywords are unique");
        assert_eq!(validate("A2", "!a", "y", Some("a.md"), &others).unwrap().file, "a.md", "an edit keeps its file and keyword");
    }

    #[test]
    fn the_folder_round_trips_and_reports_broken_files() {
        let d = tempfile::tempdir().unwrap();
        let s = validate("Sig", "!sig", "Best", None, &[]).unwrap();
        save(d.path(), &s).unwrap();
        std::fs::write(d.path().join("bad.md"), "---\nnope\n---\n").unwrap();
        std::fs::write(d.path().join("notes.txt"), "ignored").unwrap();
        let (ok, errors) = load(d.path());
        assert_eq!(ok, std::slice::from_ref(&s));
        assert_eq!(errors.len(), 1);
        delete(d.path(), &s.file).unwrap();
        delete(d.path(), "gone.md").unwrap();
        assert!(load(d.path()).0.is_empty());
    }
}

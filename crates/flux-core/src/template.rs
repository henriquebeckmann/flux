//! Placeholders shared by quicklinks and snippets: `{argument}` (or `{query}`), `{argument name="Recipient"}`,
//! `{clipboard}`, `{date}`, `{time}`, `{datetime}`, `{day}`, `{uuid}` and `{cursor}`. A token that is not one of these
//! (or is malformed) stays in the text exactly as written.

/// One placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// What the user is asked for. `""` is the unnamed one (`{argument}`, `{query}`), which takes the text typed after
    /// a keyword.
    Argument(String),
    Clipboard,
    /// `YYYY-MM-DD`.
    Date,
    /// `HH:MM`.
    Time,
    /// `YYYY-MM-DD HH:MM`.
    DateTime,
    /// The weekday's name (`Monday`).
    Day,
    /// A random UUID (version 4), a new one per token.
    Uuid,
    /// Where the caret should end up; removed from the text.
    Cursor,
}

/// What the placeholders become.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    /// The unnamed argument (the text typed after a keyword).
    pub query: &'a str,
    /// Named arguments: (name, value), names matched without regard to case.
    pub arguments: &'a [(&'a str, &'a str)],
    pub clipboard: &'a str,
    /// Local time, `YYYY-MM-DD HH:MM:SS` (shorter is fine: what is missing comes out empty).
    pub now: &'a str,
}

impl Context<'_> {
    fn argument(&self, name: &str) -> &str {
        if name.is_empty() {
            return self.query;
        }
        self.arguments.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| *v).unwrap_or("")
    }
}

/// `name` or `name key="value"` / `name key=value` → the token, if it is one.
fn token(inner: &str) -> Option<Token> {
    let inner = inner.trim();
    let (name, params) = match inner.split_once(char::is_whitespace) {
        Some((n, p)) => (n, p.trim()),
        None => (inner, ""),
    };
    let name = name.to_ascii_lowercase();
    let simple = |t: Token| params.is_empty().then_some(t);
    match name.as_str() {
        "query" | "argument" if params.is_empty() => Some(Token::Argument(String::new())),
        "argument" => {
            let value = params.strip_prefix("name")?.trim_start().strip_prefix('=')?.trim();
            let value = match value.strip_prefix(['"', '\u{201c}']) {
                Some(quoted) => quoted.strip_suffix(['"', '\u{201d}'])?,
                None => value,
            };
            (!value.is_empty() && !value.contains('"')).then(|| Token::Argument(value.to_string()))
        }
        "clipboard" => simple(Token::Clipboard),
        "date" => simple(Token::Date),
        "time" => simple(Token::Time),
        "datetime" => simple(Token::DateTime),
        "day" => simple(Token::Day),
        "uuid" => simple(Token::Uuid),
        "cursor" => simple(Token::Cursor),
        _ => None,
    }
}

/// Splits `text` into literal pieces and tokens; `{unknown}` and an unclosed `{` stay literal.
pub fn parts(text: &str) -> Vec<(&str, Option<Token>)> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(len) = rest[open..].find('}') else { break };
        match token(&rest[open + 1..open + len]) {
            Some(t) => {
                if open > 0 {
                    out.push((&rest[..open], None));
                }
                out.push((&rest[open..=open + len], Some(t)));
                rest = &rest[open + len + 1..];
            }
            None => {
                out.push((&rest[..=open], None));
                rest = &rest[open + 1..];
            }
        }
    }
    if !rest.is_empty() {
        out.push((rest, None));
    }
    out
}

/// The tokens of `text`, in order.
pub fn tokens(text: &str) -> impl Iterator<Item = Token> + '_ {
    parts(text).into_iter().filter_map(|(_, t)| t)
}

/// The arguments `text` asks for, each once, in the order they first appear (`""` is the unnamed one).
pub fn arguments(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in tokens(text) {
        if let Token::Argument(name) = t
            && !out.iter().any(|n| n.eq_ignore_ascii_case(&name))
        {
            out.push(name);
        }
    }
    out
}

/// Percent-encodes everything but the unreserved characters, so a value never breaks the link around it.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `text` with its tokens filled in. `encode`: the values are percent-encoded and trimmed (a link); otherwise they go in
/// as they are (a snippet). Values are never expanded again, so a `{date}` inside the clipboard stays literal.
pub fn expand(text: &str, ctx: &Context, encode: bool) -> String {
    let date = ctx.now.get(..10).unwrap_or("");
    let time = ctx.now.get(11..16).unwrap_or("");
    parts(text)
        .into_iter()
        .map(|(literal, t)| {
            let Some(t) = t else { return literal.to_string() };
            let value = match t {
                Token::Argument(name) => ctx.argument(&name).to_string(),
                Token::Clipboard => ctx.clipboard.to_string(),
                Token::Date => date.to_string(),
                Token::Time => time.to_string(),
                Token::DateTime => format!("{date} {time}").trim().to_string(),
                Token::Day => crate::dates::Date::parse(date).map(|d| WEEKDAYS[d.weekday() as usize].to_string()).unwrap_or_default(),
                Token::Uuid => uuid_v4(),
                Token::Cursor => String::new(),
            };
            if encode { percent_encode(value.trim()) } else { value }
        })
        .collect()
}

/// Indexed by `Date::weekday` (Monday = 0).
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// A random UUID, version 4, from the kernel's random source.
fn uuid_v4() -> String {
    use std::io::Read;
    let mut b = [0u8; 16];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        // no random source: still unique enough for a template, from the clock
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b = nanos.to_le_bytes();
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-04 09:05:33";

    #[test]
    fn values_go_in_as_they_are_or_encoded_for_a_link() {
        let ctx = Context { query: " rust & lua ", clipboard: "a/b", now: NOW, ..Default::default() };
        assert_eq!(expand("q={query} c={clipboard}", &ctx, false), "q= rust & lua  c=a/b");
        assert_eq!(expand("https://x.dev/s?q={query}&c={clipboard}", &ctx, true), "https://x.dev/s?q=rust%20%26%20lua&c=a%2Fb");
        assert_eq!(expand("https://x.dev/é", &ctx, true), "https://x.dev/é", "only values are encoded");
    }

    #[test]
    fn dates_and_times_come_from_the_local_now() {
        let ctx = Context { now: NOW, ..Default::default() };
        assert_eq!(expand("{date}|{time}|{datetime}|{day}", &ctx, false), "2026-12-04|09:05|2026-12-04 09:05|Friday");
        assert_eq!(expand("{ Date }", &ctx, false), "2026-12-04", "names ignore case and spaces");
    }

    #[test]
    fn named_arguments_and_the_unnamed_one() {
        let args = [("Recipient", "Ana"), ("topic", "the plan")];
        let ctx = Context { query: "q", arguments: &args, ..Default::default() };
        assert_eq!(expand("Hi {argument name=\"recipient\"}, about {argument name=topic}: {argument}", &ctx, false), "Hi Ana, about the plan: q");
        assert_eq!(expand("{argument name=\u{201c}Recipient\u{201d}}", &ctx, false), "Ana", "smart quotes work too");
        assert_eq!(expand("{argument name=\"Missing\"}", &ctx, false), "");
        let text = "{argument name=\"B\"} {query} {argument name=\"a\"} {argument name=\"b\"} {argument}";
        assert_eq!(arguments(text), ["B", "", "a"], "each once, first appearance wins");
    }

    #[test]
    fn unknown_malformed_and_unclosed_tokens_stay_as_written() {
        let ctx = Context { query: "x", ..Default::default() };
        for text in ["{nope}", "{query", "{date format=x}", "{argument name=}", "{argument nome=\"a\"}", "{}"] {
            assert_eq!(expand(text, &ctx, false), text);
        }
        assert_eq!(expand("a{cursor}b", &ctx, false), "ab");
        assert_eq!(expand("{clipboard}", &Context { clipboard: "{date}", ..ctx }, false), "{date}", "values are not expanded again");
    }

    #[test]
    fn uuids_are_version_4_and_new_each_time() {
        let out = expand("{uuid} {uuid}", &Context::default(), false);
        let (a, b) = out.split_once(' ').unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(a.as_bytes()[14], b'4');
        assert!(matches!(a.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }
}

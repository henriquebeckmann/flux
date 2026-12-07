//! Quicklinks: named URLs, optionally with a keyword, opened from the launcher. The link may carry
//! placeholders (`{query}`, `{clipboard}`, `{date}`) that are filled in when it is opened.

/// Prefix of the command ids of quicklinks (`quicklink:7`).
pub const ID_PREFIX: &str = "quicklink:";

/// What a quicklink is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// Found by name or keyword, opens its link.
    #[default]
    Link,
    /// Also offered for anything typed in the launcher, which goes into its `{query}`.
    Search,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Link => "link",
            Kind::Search => "search",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "search" { Kind::Search } else { Kind::Link }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Quicklink {
    pub id: i64,
    pub name: String,
    pub url: String,
    /// What to type to find it fast; empty when it has none.
    pub keyword: String,
    pub kind: Kind,
}

impl Quicklink {
    pub fn command_id(&self) -> String {
        format!("{ID_PREFIX}{}", self.id)
    }

    /// Whether the link has a `{query}` (or `{argument}`) placeholder, i.e. text typed after the keyword goes into it.
    pub fn takes_query(&self) -> bool {
        placeholders(&self.url).any(|p| p == Placeholder::Query)
    }

    pub fn needs_clipboard(&self) -> bool {
        placeholders(&self.url).any(|p| p == Placeholder::Clipboard)
    }
}

/// The site the link points to as `scheme://host[:port]` (`None` for `mailto:` or anything that is not a plain host name).
fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    let host_ok = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    (matches!(scheme.as_str(), "http" | "https") && host_ok && port_ok).then(|| format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

/// The image-cache key of the site's favicon, which the platform layer fetches from the site itself (the page's
/// `<link rel="icon">`, else `/favicon.ico`). Only the site is involved: no third party, no path, nothing typed.
pub fn favicon_url(url: &str) -> Option<String> {
    Some(format!("favicon:{}", origin(url)?))
}

/// The icon of a quicklink: its site's favicon, or a link/search symbol while that loads or when there is none.
pub fn icon(link: &Quicklink) -> flux_api::Icon {
    use flux_api::{Icon, IconKind, Image, ImageMask, ImageSource};
    let fallback = if link.kind == Kind::Search { "search" } else { "link" };
    match favicon_url(&link.url) {
        Some(url) => Icon { kind: IconKind::Image(Image { source: ImageSource::Url(url), mask: ImageMask::RoundedRectangle, fallback: Some(fallback.into()) }), tint: None },
        None => Icon { kind: IconKind::Named(fallback.into()), tint: Some("orange".into()) },
    }
}

pub fn id_of(command_id: &str) -> Option<i64> {
    command_id.strip_prefix(ID_PREFIX)?.parse().ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placeholder {
    Query,
    Clipboard,
    Date,
}

fn placeholder(name: &str) -> Option<Placeholder> {
    match name.trim().to_ascii_lowercase().as_str() {
        "query" | "argument" => Some(Placeholder::Query),
        "clipboard" => Some(Placeholder::Clipboard),
        "date" => Some(Placeholder::Date),
        _ => None,
    }
}

/// Splits the link into literal text and placeholders; `{unknown}` stays literal.
fn parts(url: &str) -> Vec<(&str, Option<Placeholder>)> {
    let mut out = vec![];
    let mut rest = url;
    while let Some(open) = rest.find('{') {
        let Some(len) = rest[open..].find('}') else { break };
        match placeholder(&rest[open + 1..open + len]) {
            Some(p) => {
                if open > 0 {
                    out.push((&rest[..open], None));
                }
                out.push((&rest[open..=open + len], Some(p)));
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

fn placeholders(url: &str) -> impl Iterator<Item = Placeholder> + '_ {
    parts(url).into_iter().filter_map(|(_, p)| p)
}

/// What the placeholders become.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    pub query: &'a str,
    pub clipboard: &'a str,
    /// `YYYY-MM-DD`.
    pub date: &'a str,
}

/// Percent-encodes everything but the unreserved characters, so a value never breaks the link around it.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The link with its placeholders filled in (values encoded).
pub fn expand(url: &str, ctx: &Context) -> String {
    parts(url)
        .into_iter()
        .map(|(text, p)| match p {
            None => text.to_string(),
            Some(Placeholder::Query) => encode(ctx.query.trim()),
            Some(Placeholder::Clipboard) => encode(ctx.clipboard.trim()),
            Some(Placeholder::Date) => encode(ctx.date),
        })
        .collect()
}

/// `keyword rest of the search` (or `name rest of the search`) → the quicklink and `rest of the search`. The
/// keyword wins over a name; a name may have several words.
pub fn split_query<'a>(query: &'a str, links: &'a [Quicklink]) -> Option<(&'a Quicklink, &'a str)> {
    let query = query.trim_start();
    if let Some((word, rest)) = query.split_once(char::is_whitespace) {
        if let Some(link) = links.iter().find(|l| !l.keyword.is_empty() && l.keyword.eq_ignore_ascii_case(word)) {
            return Some((link, rest.trim()));
        }
    }
    links
        .iter()
        .filter(|l| !l.name.is_empty())
        .filter_map(|l| {
            let head = query.get(..l.name.len())?;
            let rest = query[l.name.len()..].strip_prefix(char::is_whitespace)?;
            head.eq_ignore_ascii_case(&l.name).then_some((l, rest.trim()))
        })
        .max_by_key(|(l, _)| l.name.len())
}

/// Checks what the user typed for a quicklink; `others` are the other quicklinks (a keyword is unique). Returns the
/// cleaned-up values, or what to fix.
pub fn validate(name: &str, url: &str, keyword: &str, kind: Kind, id: Option<i64>, others: &[Quicklink]) -> Result<Quicklink, String> {
    let (name, url, keyword) = (name.trim(), url.trim(), keyword.trim());
    if name.is_empty() {
        return Err("Name is required".into());
    }
    if url.is_empty() {
        return Err("Link is required".into());
    }
    let lower = url.to_ascii_lowercase();
    let after = ["https://", "http://", "mailto:"].iter().find_map(|s| lower.strip_prefix(s));
    if after.is_none_or(|rest| rest.is_empty() || rest.starts_with('/')) || url.contains(char::is_whitespace) {
        return Err("Link must be a web address (http:// or https://) or a mailto: address, without spaces".into());
    }
    if keyword.contains(char::is_whitespace) {
        return Err("Keyword cannot contain spaces".into());
    }
    if !keyword.is_empty() && others.iter().any(|l| Some(l.id) != id && l.keyword.eq_ignore_ascii_case(keyword)) {
        return Err(format!("Keyword \"{keyword}\" is already used by another quicklink"));
    }
    let link = Quicklink { id: id.unwrap_or(0), name: name.into(), url: url.into(), keyword: keyword.into(), kind };
    if kind == Kind::Search && !link.takes_query() {
        return Err("A Search quicklink needs {query} in its link, where what you type goes".into());
    }
    Ok(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: i64, name: &str, url: &str, keyword: &str) -> Quicklink {
        Quicklink { id, name: name.into(), url: url.into(), keyword: keyword.into(), kind: Kind::Link }
    }

    #[test]
    fn placeholders_are_filled_in_and_encoded() {
        let ctx = Context { query: " rust & lua ", clipboard: "a/b", date: "2026-12-04" };
        assert_eq!(expand("https://x.dev/s?q={query}", &ctx), "https://x.dev/s?q=rust%20%26%20lua");
        assert_eq!(expand("https://x.dev/{Argument}/{clipboard}/{ date }", &ctx), "https://x.dev/rust%20%26%20lua/a%2Fb/2026-12-04");
        assert_eq!(expand("https://x.dev/{nope}/{query", &ctx), "https://x.dev/{nope}/{query", "unknown or unclosed braces stay");
        assert_eq!(expand("https://x.dev/?q={query}", &Context::default()), "https://x.dev/?q=");
        assert_eq!(expand("https://x.dev/é", &ctx), "https://x.dev/é", "only placeholder values are encoded");
        assert_eq!(expand("https://x.dev/?q={query}", &Context { query: "é", ..ctx }), "https://x.dev/?q=%C3%A9");
    }

    #[test]
    fn only_a_query_placeholder_takes_the_text_typed_after_the_keyword() {
        assert!(link(1, "S", "https://x.dev/?q={query}", "s").takes_query());
        assert!(link(1, "S", "https://x.dev/?q={argument}", "s").takes_query());
        assert!(!link(1, "S", "https://x.dev/{clipboard}", "s").takes_query());
        assert!(!link(1, "S", "https://x.dev", "s").takes_query());
    }

    #[test]
    fn the_keyword_is_told_apart_from_the_rest_of_the_search() {
        let links = [link(1, "GitHub", "https://github.com/search?q={query}", "gh"), link(2, "No keyword", "https://a.b", "")];
        let (l, rest) = split_query("GH  rust lang ", &links).unwrap();
        assert_eq!((l.id, rest), (1, "rust lang"));
        assert!(split_query("gh", &links).is_none(), "a lone keyword is the plain search");
        assert!(split_query("g rust", &links).is_none());
        let (l, rest) = split_query("github rust", &links).unwrap();
        assert_eq!((l.id, rest), (1, "rust"), "the name works when there is no keyword");
        assert!(split_query("githubx rust", &links).is_none());
        assert!(split_query(" rust", &links).is_none());
    }

    #[test]
    fn validation_trims_and_refuses_bad_input() {
        let others = [link(1, "GitHub", "https://github.com", "gh")];
        let ok = validate(" Docs ", " https://docs.rs ", " d ", Kind::Link, None, &others).unwrap();
        assert_eq!((ok.name.as_str(), ok.url.as_str(), ok.keyword.as_str()), ("Docs", "https://docs.rs", "d"));
        assert!(validate("Mail", "mailto:me@x.dev", "", Kind::Link, None, &others).is_ok());
        assert!(validate("Search", "https://x.dev/?q={query}", "", Kind::Link, None, &others).is_ok());
        assert!(validate("", "https://a.b", "", Kind::Link, None, &others).unwrap_err().contains("Name"));
        assert!(validate("A", " ", "", Kind::Link, None, &others).unwrap_err().contains("Link is required"));
        for bad in ["github.com", "ftp://a.b", "javascript:alert(1)", "https://", "https:///x", "https://a b", "{query}.com"] {
            assert!(validate("A", bad, "", Kind::Link, None, &others).unwrap_err().contains("Link must be"), "{bad}");
        }
        assert!(validate("A", "https://a.b", "g h", Kind::Link, None, &others).unwrap_err().contains("spaces"));
        assert!(validate("A", "https://a.b", "GH", Kind::Link, None, &others).unwrap_err().contains("already used"));
        assert!(validate("A", "https://a.b", "", Kind::Search, None, &others).unwrap_err().contains("{query}"));
        assert!(validate("S", "https://a.b/?q={query}", "", Kind::Search, None, &others).is_ok());
        assert!(validate("A", "https://a.b", "GH", Kind::Link, Some(1), &others).is_ok(), "a quicklink keeps its own keyword");
    }

    #[test]
    fn the_favicon_comes_from_the_site_alone() {
        let f = |u: &str| favicon_url(u);
        assert_eq!(f("https://www.google.com/search?q={query}").as_deref(), Some("favicon:https://www.google.com"));
        assert_eq!(f("HTTP://User:pw@Git.Example.org:8443/x#y").as_deref(), Some("favicon:http://git.example.org:8443"));
        assert_eq!(f("http://localhost:3000/x").as_deref(), Some("favicon:http://localhost:3000"));
        assert_eq!(f("https://10.1.2.3").as_deref(), Some("favicon:https://10.1.2.3"));
        for none in ["mailto:me@x.dev", "https://{query}.dev", "https://a b.dev", "https://x.dev:{p}", "ftp://x.dev", "https://"] {
            assert_eq!(f(none), None, "{none}");
        }
    }

    #[test]
    fn command_ids_round_trip() {
        assert_eq!(id_of(&link(7, "", "", "").command_id()), Some(7));
        assert_eq!(id_of("app:firefox"), None);
        assert_eq!(id_of("quicklink:x"), None);
    }
}

//! Fetching a site's own favicon for a quicklink, the way a browser does: read the page's `<link rel="icon">`, else
//! try `/favicon.ico`, and keep a PNG/SVG/… copy in the image cache. The key is `favicon:<origin>` (`favicon:https://git.example.org`).
//!
//! These keys only come from quicklinks the user saved themselves (extensions can only ask for http(s) images, see the
//! runtime), which is why, unlike [`crate::images`], the site itself may be on a private network. What stays strict:
//! redirects are followed only inside the same host, sizes and times are capped, and every file is checked by its bytes.
//! An icon hosted on *another* host goes through [`crate::images::fetch_blocking`], so that one must be public.

use std::{
    io::Cursor,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::Url;

pub const SCHEME: &str = "favicon:";
/// How much of the home page is read to find the icon's `<link>`.
const MAX_PAGE_BYTES: usize = 64 * 1024;
const MAX_ICON_BYTES: usize = 1024 * 1024;
const MAX_REDIRECTS: usize = 3;
/// Icons are drawn small; bigger ones (ICO files carry up to 256 px) are scaled down.
const ICON_PX: u32 = 64;
/// Candidates tried before giving up.
const MAX_CANDIDATES: usize = 4;

/// Gets the favicon of the origin in `key`, or returns the cached copy. Blocks; run it on a background thread.
pub fn fetch_blocking(key: &str, dir: &Path) -> Result<PathBuf, String> {
    if let Some(p) = crate::images::cached(key, dir) {
        return Ok(p);
    }
    let origin = key.strip_prefix(SCHEME).ok_or("not a favicon key")?;
    let origin = Url::parse(origin).map_err(|e| format!("invalid origin: {e}"))?;
    if !matches!(origin.scheme(), "http" | "https") || origin.host_str().is_none() {
        return Err("only http(s) sites".into());
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let site = rt.block_on(Site::connect(&origin))?;

    let mut candidates = vec![];
    if let Ok((page_url, html)) = rt.block_on(site.get(origin.clone(), MAX_PAGE_BYTES, true)) {
        candidates = icon_links(&String::from_utf8_lossy(&html), &page_url);
    }
    if let Ok(default) = origin.join("/favicon.ico")
        && !candidates.contains(&default)
    {
        candidates.push(default);
    }
    let mut last = "no icon found".to_string();
    for url in candidates.into_iter().take(MAX_CANDIDATES) {
        let bytes = if same_host(&url, &origin) {
            rt.block_on(site.get(url.clone(), MAX_ICON_BYTES, false)).map(|(_, b)| b)
        } else {
            // another host (a CDN): the strict, public-only downloader
            crate::images::fetch_blocking(url.as_str(), dir).and_then(|p| std::fs::read(p).map_err(|e| e.to_string()))
        };
        match bytes.and_then(|b| normalise(&b)) {
            Ok((ext, bytes)) => {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                let path = dir.join(format!("{}.{ext}", crate::images::cache_name(key)));
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                return Ok(path);
            }
            Err(e) => last = format!("{url}: {e}"),
        }
    }
    Err(last)
}

fn same_host(a: &Url, b: &Url) -> bool {
    a.host_str() == b.host_str() && a.port_or_known_default() == b.port_or_known_default()
}

/// One site, with the connection pinned to the address its name resolved to.
struct Site {
    client: reqwest::Client,
    origin: Url,
}

impl Site {
    async fn connect(origin: &Url) -> Result<Site, String> {
        let host = origin.host_str().ok_or("no host")?.to_string();
        let port = origin.port_or_known_default().unwrap_or(80);
        let mut builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(10)).user_agent(concat!(
            "Flux/",
            env!("CARGO_PKG_VERSION"),
            " (favicon loader)"
        ));
        if host.parse::<IpAddr>().is_err() {
            let addr: SocketAddr = tokio::net::lookup_host((host.as_str(), port)).await.map_err(|e| format!("cannot resolve {host}: {e}"))?.next().ok_or("no address")?;
            builder = builder.resolve(&host, addr);
        }
        Ok(Site { client: builder.build().map_err(|e| e.to_string())?, origin: origin.clone() })
    }

    /// GET `url`, following redirects that stay on this host. A body past `cap` is an error, or (with `truncate`) just cut.
    async fn get(&self, mut url: Url, cap: usize, truncate: bool) -> Result<(Url, Vec<u8>), String> {
        for _ in 0..=MAX_REDIRECTS {
            if !same_host(&url, &self.origin) || !matches!(url.scheme(), "http" | "https") {
                return Err(format!("{url} leaves the site"));
            }
            let mut resp = self.client.get(url.clone()).send().await.map_err(|e| e.to_string())?;
            if resp.status().is_redirection() {
                let next = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).and_then(|l| url.join(l).ok()).ok_or("bad redirect")?;
                url = next;
                continue;
            }
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let mut body = Vec::new();
            while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
                if body.len() + chunk.len() > cap {
                    if truncate {
                        body.extend_from_slice(&chunk[..cap - body.len()]);
                        break;
                    }
                    return Err("response too large".into());
                }
                body.extend_from_slice(&chunk);
            }
            return Ok((url, body));
        }
        Err("too many redirects".into())
    }
}

/// The icons a page declares, best first: PNG/SVG, then Apple's touch icons, then `.ico`.
pub fn icon_links(html: &str, page: &Url) -> Vec<Url> {
    let lower = html.to_ascii_lowercase();
    let mut found: Vec<(u8, Url)> = vec![];
    let mut at = 0;
    while let Some(start) = lower[at..].find("<link") {
        let from = at + start;
        let Some(len) = lower[from..].find('>') else { break };
        let tag = &html[from + 5..from + len];
        at = from + len;
        let (rel, href) = (attr(tag, "rel"), attr(tag, "href"));
        let (Some(rel), Some(href)) = (rel, href) else { continue };
        let rel = rel.to_ascii_lowercase();
        let tokens: Vec<&str> = rel.split_whitespace().collect();
        let touch = tokens.iter().any(|t| t.starts_with("apple-touch-icon"));
        if !(tokens.contains(&"icon") || touch) || href.starts_with("data:") {
            continue;
        }
        let Ok(url) = page.join(href.trim()) else { continue };
        let path = url.path().to_ascii_lowercase();
        let score = if path.ends_with(".ico") {
            1
        } else if touch {
            2
        } else {
            3
        };
        if !found.iter().any(|(_, u)| *u == url) {
            found.push((score, url));
        }
    }
    found.sort_by_key(|(score, _)| std::cmp::Reverse(*score)); // stable: the page's order breaks ties
    found.into_iter().map(|(_, u)| u).collect()
}

/// The value of attribute `name` in the inside of a tag (quoted or bare).
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let start = from + i;
        from = start + name.len();
        let before_ok = start == 0 || lower.as_bytes()[start - 1].is_ascii_whitespace();
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=').filter(|_| before_ok) else { continue };
        let rest = rest.trim_start();
        return match rest.chars().next()? {
            q @ ('"' | '\'') => rest[1..].split(q).next(),
            _ => rest.split(|c: char| c.is_whitespace() || c == '>').next(),
        };
    }
    None
}

/// What to store for these bytes: the file extension and the (possibly converted) content. `.ico` becomes a PNG.
fn normalise(bytes: &[u8]) -> Result<(&'static str, Vec<u8>), String> {
    if bytes.starts_with(&[0, 0, 1, 0]) {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Ico).map_err(|e| format!("bad .ico: {e}"))?;
        let img = if img.width().max(img.height()) > ICON_PX { img.resize(ICON_PX, ICON_PX, image::imageops::FilterType::Lanczos3) } else { img };
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        return Ok(("png", png.into_inner()));
    }
    let ext = crate::images::sniff(bytes).ok_or("not an image")?;
    Ok((ext, bytes.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        io::{Read, Write},
        net::TcpListener,
    };

    fn page() -> Url {
        Url::parse("https://git.example.org/some/page").unwrap()
    }

    fn links(html: &str) -> Vec<String> {
        icon_links(html, &page()).into_iter().map(|u| u.to_string()).collect()
    }

    #[test]
    fn the_declared_icons_are_found_resolved_and_ranked() {
        let html = r#"<head><LINK rel="shortcut icon" href="/fav.ico">
            <link href='/assets/f.png' rel='icon' type="image/png"/>
            <link rel="apple-touch-icon" href="touch.png">
            <link rel="mask-icon" href="/mask.svg"><link rel="stylesheet" href="/a.css">
            <link rel=icon href=//cdn.example.net/i.svg>
            <link rel="icon" href="data:image/png;base64,AAAA"></head>"#;
        assert_eq!(
            links(html),
            ["https://git.example.org/assets/f.png", "https://cdn.example.net/i.svg", "https://git.example.org/some/touch.png", "https://git.example.org/fav.ico"]
        );
        assert!(links("<p>no links</p><link rel=icon").is_empty(), "an unfinished tag is ignored");
    }

    /// A 2-image ICO (16 and 128 px) as a site would serve it.
    fn ico() -> Vec<u8> {
        use image::{
            ExtendedColorType,
            codecs::ico::{IcoEncoder, IcoFrame},
        };
        let frame = |n: u32| IcoFrame::as_png(&vec![200u8; (n * n * 4) as usize], n, n, ExtendedColorType::Rgba8).unwrap();
        let mut out = vec![];
        IcoEncoder::new(&mut out).encode_images(&[frame(16), frame(128)]).unwrap();
        out
    }

    #[test]
    fn an_ico_becomes_a_png_no_bigger_than_the_icon_size() {
        let (ext, png) = normalise(&ico()).unwrap();
        assert_eq!(ext, "png");
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!((img.width(), img.height()), (ICON_PX, ICON_PX), "the biggest image, scaled down");
        assert_eq!(normalise(b"\x89PNG\r\n\x1a\n..").unwrap().0, "png");
        assert!(normalise(b"<html>nope</html>").is_err());
        assert!(normalise(&[0, 0, 1, 0, 9, 9]).is_err(), "a broken .ico is refused");
    }

    /// Serves `routes` (path -> (status, extra header, body)) on a loopback port; returns the origin.
    fn serve(routes: HashMap<&'static str, (u16, String, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (status, header, body) = routes.get(path.as_str()).cloned().unwrap_or((404, String::new(), b"nope".to_vec()));
                let _ = write!(stream, "HTTP/1.1 {status} X\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn png() -> Vec<u8> {
        let mut out = Cursor::new(vec![]);
        image::DynamicImage::new_rgba8(8, 8).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn the_icon_is_read_from_the_page_even_on_a_private_address_and_cached() {
        let routes = HashMap::from([
            ("/", (200, String::new(), br#"<link rel="icon" href="/old">"#.to_vec())),
            ("/old", (301, "Location: /assets/new.png\r\n".into(), vec![])),
            ("/assets/new.png", (200, String::new(), png())),
        ]);
        let origin = serve(routes);
        let dir = tempfile::tempdir().unwrap();
        let key = format!("{SCHEME}{origin}");
        let path = fetch_blocking(&key, dir.path()).unwrap();
        assert_eq!(path.extension().unwrap(), "png");
        assert_eq!(std::fs::read(&path).unwrap(), png());
        assert_eq!(crate::images::cached(&key, dir.path()), Some(path), "found again by the image cache without the network");
    }

    #[test]
    fn without_a_link_favicon_ico_is_tried_and_converted() {
        let routes = HashMap::from([("/", (200, String::new(), b"<html>no icon</html>".to_vec())), ("/favicon.ico", (200, String::new(), ico()))]);
        let dir = tempfile::tempdir().unwrap();
        let path = fetch_blocking(&format!("{SCHEME}{}", serve(routes)), dir.path()).unwrap();
        let img = image::open(&path).unwrap();
        assert_eq!(img.width(), ICON_PX);
    }

    #[test]
    fn redirects_away_from_the_site_and_non_images_are_refused() {
        let routes = HashMap::from([
            ("/", (200, String::new(), b"<link rel=icon href=/away>".to_vec())),
            ("/away", (302, "Location: http://127.0.0.2:9/x.png\r\n".into(), vec![])),
            ("/favicon.ico", (200, String::new(), b"<html>login</html>".to_vec())),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let err = fetch_blocking(&format!("{SCHEME}{}", serve(routes)), dir.path()).unwrap_err();
        assert!(err.contains("not an image"), "{err}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(fetch_blocking("favicon:ftp://x.org", dir.path()).is_err());
        assert!(fetch_blocking("https://x.org", dir.path()).is_err());
    }
}

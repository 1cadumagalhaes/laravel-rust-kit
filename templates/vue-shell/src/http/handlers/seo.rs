//! Public SEO endpoints (`GET /sitemap.xml`, `GET /robots.txt`).
//!
//! Base URLs come strictly from `APP_URL` / `laravel::config().app.url` (never
//! from `Host` or `X-Forwarded-Host` headers) and are normalized and escaped to
//! prevent XML and CRLF injection.

use laravel::http::Response;

/// Public routes listed in `/sitemap.xml`.
pub const SITEMAP_PATHS: &[&str] = &[
    "/",
    "/checkout/public",
    "/terms",
    "/privacy",
    "/contact",
    "/status",
];

/// Private route prefixes disallowed in `/robots.txt`.
pub const ROBOTS_DISALLOW_PATHS: &[&str] = &["/admin", "/settings", "/api", "/mcp", "/dashboard"];

const DEFAULT_BASE_URL: &str = "http://localhost";

/// Serves `/sitemap.xml` with `application/xml; charset=utf-8`.
pub async fn sitemap_xml() -> Response {
    let base_url = configured_base_url();
    Response::new(render_sitemap_xml(&base_url))
        .with_header("content-type", "application/xml; charset=utf-8")
}

/// Serves `/robots.txt` with `text/plain; charset=utf-8`.
pub async fn robots_txt() -> Response {
    let base_url = configured_base_url();
    Response::new(render_robots_txt(&base_url))
        .with_header("content-type", "text/plain; charset=utf-8")
}

/// Strictly escape XML special characters.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Normalize a configured base URL, rejecting control chars and stripping trailing slashes.
///
/// Only `http://` and `https://` URLs with a non-empty host are accepted; all
/// other inputs fall back to `"http://localhost"`.
#[must_use]
pub fn normalize_base_url(raw: &str) -> String {
    if raw.chars().any(char::is_control) {
        return DEFAULT_BASE_URL.to_owned();
    }
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return DEFAULT_BASE_URL.to_owned();
    }

    let rest = if let Some(prefix) = trimmed.get(..7)
        && prefix.eq_ignore_ascii_case("http://")
    {
        &trimmed[7..]
    } else if let Some(prefix) = trimmed.get(..8)
        && prefix.eq_ignore_ascii_case("https://")
    {
        &trimmed[8..]
    } else {
        return DEFAULT_BASE_URL.to_owned();
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return DEFAULT_BASE_URL.to_owned();
    }

    // Drop query/fragment suffixes so sitemap entries stay clean paths.
    let path_end = trimmed.find(['?', '#']).unwrap_or(trimmed.len());
    let without_query = trimmed[..path_end].trim_end_matches('/');
    if without_query.is_empty() {
        DEFAULT_BASE_URL.to_owned()
    } else {
        without_query.to_owned()
    }
}

/// Render a UTF-8 XML sitemap for all [`SITEMAP_PATHS`].
#[must_use]
pub fn render_sitemap_xml(base_url: &str) -> String {
    let base = normalize_base_url(base_url);
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for path in SITEMAP_PATHS {
        let loc = format!("{base}{path}");
        xml.push_str("  <url><loc>");
        xml.push_str(&escape_xml(&loc));
        xml.push_str("</loc></url>\n");
    }
    xml.push_str("</urlset>\n");
    xml
}

/// Render a `robots.txt` document disallowing private application prefixes.
#[must_use]
pub fn render_robots_txt(base_url: &str) -> String {
    let base = normalize_base_url(base_url);
    let mut txt = String::from("User-agent: *\nAllow: /\n");
    for path in ROBOTS_DISALLOW_PATHS {
        txt.push_str("Disallow: ");
        txt.push_str(path);
        txt.push('\n');
    }
    txt.push_str("Sitemap: ");
    txt.push_str(&base);
    txt.push_str("/sitemap.xml\n");
    txt
}

fn configured_base_url() -> String {
    std::env::var("APP_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| laravel::config().app.url.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_xml_escapes_all_five_special_characters() {
        assert_eq!(
            escape_xml(r#"<url>&"'</url>"#),
            "&lt;url&gt;&amp;&quot;&apos;&lt;/url&gt;"
        );
    }

    #[test]
    fn normalize_base_url_strips_trailing_slashes_and_rejects_bad_schemes() {
        assert_eq!(
            normalize_base_url("https://example.test///"),
            "https://example.test"
        );
        assert_eq!(
            normalize_base_url("http://example.test:8080/sub/"),
            "http://example.test:8080/sub"
        );
        assert_eq!(
            normalize_base_url("https://example.test/?q=1#frag"),
            "https://example.test"
        );
        assert_eq!(
            normalize_base_url("javascript:alert(1)"),
            "http://localhost"
        );
        assert_eq!(normalize_base_url("ftp://example.test"), "http://localhost");
        assert_eq!(normalize_base_url("https://"), "http://localhost");
        assert_eq!(
            normalize_base_url("https://user@example.test"),
            "http://localhost"
        );
        assert_eq!(normalize_base_url("   "), "http://localhost");
    }

    #[test]
    fn normalize_base_url_neutralizes_crlf_injection() {
        let injected = "https://example.test\r\nAllow: /admin\r\nX: injected";
        let normalized = normalize_base_url(injected);
        assert!(!normalized.contains('\r'));
        assert!(!normalized.contains('\n'));
        assert_eq!(normalized, "http://localhost");

        let robots = render_robots_txt(injected);
        assert!(robots.contains("Disallow: /admin\n"));
        assert!(robots.contains("Sitemap: http://localhost/sitemap.xml\n"));
        assert!(!robots.contains('\r'));

        assert_eq!(
            normalize_base_url("https://example.test\n"),
            "http://localhost"
        );
        assert_eq!(
            normalize_base_url("https://example.test\0"),
            "http://localhost"
        );
    }

    #[test]
    fn render_sitemap_xml_contains_all_paths_and_escapes_output() {
        let xml = render_sitemap_xml("https://example.test/a<b&c>");
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(xml.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
        assert!(xml.contains("https://example.test/a&lt;b&amp;c&gt;/"));
        for path in SITEMAP_PATHS {
            let expected = format!("&gt;{path}</loc></url>");
            assert!(xml.contains(&expected), "missing sitemap path: {path}");
        }
        assert!(xml.ends_with("</urlset>\n"));
    }

    #[test]
    fn render_robots_txt_disallows_all_private_prefixes() {
        let robots = render_robots_txt("https://example.test/");
        assert!(robots.starts_with("User-agent: *\nAllow: /\n"));
        for path in ROBOTS_DISALLOW_PATHS {
            let line = format!("Disallow: {path}\n");
            assert!(robots.contains(&line), "missing disallow line: {line}");
        }
        assert!(robots.ends_with("Sitemap: https://example.test/sitemap.xml\n"));
    }
}

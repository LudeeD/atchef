//! Fetches a web page a user links to and picks out the recipe text, so it can
//! be turned into form fields.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{Url, header, redirect};
use scraper::{Html, Selector};
use serde_json::Value;

const MAX_PAGE_SIZE_BYTES: usize = 5 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 40_000;

// Limits for descriptions in the recipe lexicon
const MAX_DESCRIPTION_CHARS: usize = 200;
const MAX_DESCRIPTION_BYTES: usize = 500;

/// Elements whose text is never part of a recipe
const SKIPPED_ELEMENTS: &[&str] = &["script", "style", "noscript", "template", "svg", "nav", "footer"];

/// The parts of a schema.org recipe we use. The rest is mostly reviews and images.
const RECIPE_KEYS: &[&str] = &[
    "name", "description", "recipeYield", "prepTime", "cookTime", "totalTime",
    "recipeIngredient", "recipeInstructions", "inLanguage",
];

/// A client for links typed in by users. It only connects to public addresses,
/// so it can't be used to reach other services on our network.
pub fn build_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; RecipeImporter/1.0)")
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .no_proxy() // a proxy would look up the address instead of us
        .dns_resolver(std::sync::Arc::new(PublicResolver))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > 5 {
                return attempt.error("too many redirects");
            }
            match check_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(e) => attempt.error(e.to_string()),
            }
        }))
        .build()
}

/// Looks up names as usual, but leaves out addresses that aren't public.
struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|addr| is_public(addr.ip()))
                .collect();
            if addrs.is_empty() {
                return Err("no public address for this host".into());
            }
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_documentation()
                || a == 0
                || a >= 224 // multicast and reserved
                || (a == 100 && (64..128).contains(&b)) // carrier-grade NAT
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b == 18 || b == 19))) // benchmarking
        }
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            // Only 2000::/3 is public. 2001:0::/32 and 2002::/16 can wrap a
            // private IPv4 address, and 2001:db8::/32 is for documentation.
            (0x2000..0x4000).contains(&a) && a != 0x2002 && !(a == 0x2001 && (b == 0 || b == 0xdb8))
        }
    }
}

/// IP addresses in links skip the resolver, so they have to be refused here.
fn check_url(url: &Url) -> anyhow::Result<()> {
    let is_web = matches!(url.scheme(), "http" | "https") && url.port().is_none();
    if !is_web || url.domain().is_none() || !url.username().is_empty() || url.password().is_some() {
        bail!("That doesn't look like a link to a web page");
    }
    Ok(())
}

pub fn parse_link(link: &str) -> anyhow::Result<Url> {
    let link = link.trim();
    let url = if link.contains("://") {
        Url::parse(link)
    } else {
        Url::parse(&format!("https://{link}"))
    }
    .map_err(|_| anyhow!("That doesn't look like a link to a web page"))?;
    check_url(&url)?;
    Ok(url)
}

/// Returns the address we ended up at and the page's HTML.
pub async fn fetch_page(client: &reqwest::Client, url: Url) -> anyhow::Result<(Url, String)> {
    let mut response = client
        .get(url)
        .header(header::ACCEPT, "text/html")
        .send()
        .await?
        .error_for_status()?;

    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if !content_type.starts_with("text/html") && !content_type.starts_with("application/xhtml") {
        bail!("not a web page: {content_type:?}");
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_PAGE_SIZE_BYTES {
            bail!("page is too large");
        }
    }
    Ok((response.url().clone(), String::from_utf8_lossy(&body).into_owned()))
}

/// The recipe data most recipe sites embed for search engines, or else all the
/// text on the page.
pub fn recipe_text(html: &str) -> anyhow::Result<String> {
    let document = Html::parse_document(html);
    let text = embedded_recipe(&document).unwrap_or_else(|| page_text(&document));
    if text.is_empty() {
        bail!("page has no text");
    }
    Ok(text.chars().take(MAX_TEXT_CHARS).collect())
}

fn embedded_recipe(document: &Html) -> Option<String> {
    let scripts = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    document.select(&scripts).find_map(|script| {
        let json: Value = serde_json::from_str(&script.text().collect::<String>()).ok()?;
        let mut recipe = find_recipe(&json)?.clone();
        recipe.retain(|key, _| RECIPE_KEYS.contains(&key.as_str()));
        Some(Value::Object(recipe).to_string())
    })
}

/// The recipe can be the whole document, or nested in lists and other objects.
fn find_recipe(json: &Value) -> Option<&serde_json::Map<String, Value>> {
    match json {
        Value::Array(items) => items.iter().find_map(find_recipe),
        Value::Object(object) => {
            let is_recipe = match object.get("@type") {
                Some(Value::String(kind)) => kind == "Recipe",
                Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind == "Recipe"),
                _ => false,
            };
            // Without both of these, the page's text will tell us more
            if is_recipe && object.contains_key("recipeIngredient") && object.contains_key("recipeInstructions") {
                return Some(object);
            }
            object.values().find_map(find_recipe)
        }
        _ => None,
    }
}

fn page_text(document: &Html) -> String {
    let mut lines = Vec::new();
    for node in document.tree.root().descendants() {
        let Some(text) = node.value().as_text() else { continue };
        let skipped = node.ancestors().any(|parent| {
            parent.value().as_element().is_some_and(|element| SKIPPED_ELEMENTS.contains(&element.name()))
        });
        if !skipped && !text.trim().is_empty() {
            lines.push(text.trim());
        }
    }
    lines.join("\n")
}

/// Adds where the recipe came from to its description, keeping within the
/// lexicon's limits: long links are shortened to the site's name.
pub fn credit_source(description: &str, url: &Url) -> String {
    let mut link = url.clone();
    link.set_fragment(None);
    let site = url.domain().unwrap_or_default();
    let site = site.strip_prefix("www.").unwrap_or(site);
    let description = description.trim();

    [
        format!("{description} Adapted from {link}"),
        format!("{description} Adapted from {site}"),
    ]
    .into_iter()
    .map(|text| text.trim().to_string())
    .find(|text| text.chars().count() <= MAX_DESCRIPTION_CHARS && text.len() <= MAX_DESCRIPTION_BYTES)
    // The credit matters more than a long description
    .unwrap_or_else(|| format!("Adapted from {site}"))
}

/// Fetch a link and return its final address and recipe text.
pub async fn read_link(client: &reqwest::Client, url: Url) -> anyhow::Result<(Url, String)> {
    let (url, html) = fetch_page(client, url).await.context("could not fetch page")?;
    let text = recipe_text(&html)?;
    Ok((url, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_links_to_web_pages() {
        assert_eq!(parse_link(" example.com/soup ").unwrap().as_str(), "https://example.com/soup");
        assert!(parse_link("http://example.com/soup?id=1").is_ok());
        for link in [
            "", "file:///etc/passwd", "ftp://example.com", "http://127.0.0.1/", "http://2130706433/",
            "http://[::1]/", "https://example.com:8080/", "https://me:secret@example.com/",
        ] {
            assert!(parse_link(link).is_err(), "{link}");
        }
    }

    #[test]
    fn tells_public_addresses_from_internal_ones() {
        for ip in ["1.1.1.1", "172.32.0.1", "100.128.0.1", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "0.0.0.0", "10.0.0.1", "127.0.0.1", "169.254.169.254", "172.17.0.1", "192.168.1.1", "100.64.0.1",
            "224.0.0.1", "255.255.255.255", "::", "::1", "::ffff:127.0.0.1", "fc00::1", "fe80::1", "2002:7f00:1::",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn does_not_connect_to_internal_hosts() {
        let client = build_client().unwrap();
        let error = fetch_page(&client, parse_link("http://localhost/").unwrap()).await.unwrap_err();
        assert!(format!("{error:?}").contains("no public address"), "{error:?}");
    }

    #[test]
    fn prefers_the_embedded_recipe() {
        let text = recipe_text(
            r#"<p>My life story</p>
            <script type="application/ld+json">{ broken</script>
            <script type="application/ld+json">{"@graph": [{"@type": "WebPage"}, {
                "@type": ["Recipe"], "name": "Soup", "recipeIngredient": ["1 leek"],
                "recipeInstructions": "Boil.", "review": ["Yum"]
            }]}</script>"#,
        )
        .unwrap();
        assert!(text.contains("1 leek") && text.contains("Boil."), "{text}");
        assert!(!text.contains("Yum") && !text.contains("life story"), "{text}");
    }

    #[test]
    fn falls_back_to_the_text_on_the_page() {
        let html = "<title>Soup</title><nav>Home</nav><style>p{}</style><p>Boil <b>1 leek</b></p><script>x()</script>";
        assert_eq!(recipe_text(html).unwrap(), "Soup\nBoil\n1 leek");
        assert!(recipe_text("<script>render()</script>").is_err());
    }

    #[test]
    fn credit_fits_in_the_description() {
        let url = parse_link("https://www.example.com/soup#comments").unwrap();
        assert_eq!(credit_source("Warm soup.", &url), "Warm soup. Adapted from https://www.example.com/soup");
        assert_eq!(credit_source("", &url), "Adapted from https://www.example.com/soup");

        let long_url = parse_link(&format!("https://www.example.com/{}", "a".repeat(200))).unwrap();
        assert_eq!(credit_source("Warm soup.", &long_url), "Warm soup. Adapted from example.com");
        assert_eq!(credit_source(&"a".repeat(200), &url), "Adapted from example.com");
    }
}

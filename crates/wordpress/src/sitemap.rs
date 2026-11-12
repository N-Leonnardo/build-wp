//! Sitemaps: WordPress's own (`/wp-sitemap.xml`, since 5.5), Yoast's and Rank Math's
//! (`/sitemap_index.xml`), and any named in robots.txt. Indexes are followed; only this site's
//! addresses are kept.

use crate::site::{Client, SiteUrl};
use std::collections::BTreeSet;

/// Most sitemap files fetched (an index of indexes on a big shop).
pub const MAX_SITEMAPS: usize = 400;

/// What the sitemaps listed.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Found {
    /// Page addresses, in the order found, without repeats.
    pub urls: Vec<String>,
    /// The sitemap files read.
    pub sitemaps: Vec<String>,
    pub limited: bool,
}

/// The `<loc>` values of a sitemap or sitemap index, unescaped.
pub fn locs(xml: &str) -> Vec<String> {
    let Some(re) = pattern!(r"(?is)<loc>\s*(?:<!\[CDATA\[)?\s*(.*?)\s*(?:\]\]>)?\s*</loc>") else { return Vec::new() };
    re.captures_iter(xml).filter_map(|c| c.get(1)).map(|m| unescape(m.as_str())).filter(|s| !s.is_empty()).collect()
}

/// Whether the document is a sitemap index (its `<loc>`s are more sitemaps).
pub fn is_index(xml: &str) -> bool {
    xml.contains("<sitemapindex")
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#038;", "&")
}

/// Read the site's sitemaps, up to `max_urls` page addresses. Only the address lists `keep`
/// accepts (by their file's address) are read; indexes are always followed.
pub fn discover(client: &Client, max_urls: usize, keep: &dyn Fn(&str) -> bool, cancel: &dyn Fn() -> bool) -> Found {
    let site: &SiteUrl = &client.site;
    let mut queue: Vec<String> = vec![site.at("/wp-sitemap.xml"), site.at("/sitemap_index.xml"), site.at("/sitemap.xml")];
    if let Ok(robots) = client.get(&site.at("/robots.txt"))
        && robots.status == 200
    {
        for line in robots.body.lines() {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("sitemap")
            {
                let v = v.trim().to_string();
                if site.owns(&v) {
                    queue.push(v);
                }
            }
        }
    }
    let mut found = Found::default();
    let mut seen_maps = BTreeSet::new();
    let mut seen_urls = BTreeSet::new();
    let mut i = 0;
    while i < queue.len() {
        if cancel() || found.sitemaps.len() >= MAX_SITEMAPS {
            found.limited |= found.sitemaps.len() >= MAX_SITEMAPS;
            break;
        }
        let url = queue[i].clone();
        i += 1;
        if !seen_maps.insert(url.clone()) {
            continue;
        }
        let Ok(f) = client.get(&url) else { continue };
        if f.status != 200 || !(f.body.contains("<urlset") || f.body.contains("<sitemapindex")) {
            continue;
        }
        // The same sitemap reached through a redirect (sitemap.xml → wp-sitemap.xml).
        if f.final_url != url && !seen_maps.insert(f.final_url.clone()) {
            continue;
        }
        found.sitemaps.push(url.clone());
        let index = is_index(&f.body);
        if !index && !keep(&url) {
            continue;
        }
        for loc in locs(&f.body) {
            if !site.owns(&loc) {
                continue;
            }
            if index {
                // Follow the lists wanted, and nested indexes.
                if keep(&loc) || loc.contains("index") {
                    queue.push(loc);
                }
            } else if seen_urls.insert(loc.clone()) {
                if found.urls.len() >= max_urls {
                    found.limited = true;
                    return found;
                }
                found.urls.push(loc);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_locs_from_sitemaps_and_indexes() {
        let index =
            r#"<?xml version="1.0"?><sitemapindex xmlns="x"><sitemap><loc>http://localhost:8080/wp-sitemap-posts-post-1.xml</loc></sitemap></sitemapindex>"#;
        assert!(is_index(index));
        assert_eq!(locs(index), ["http://localhost:8080/wp-sitemap-posts-post-1.xml"]);
        let set =
            "<urlset><url><loc><![CDATA[ http://localhost:8080/?p=1&amp;x=2 ]]></loc></url>\n<url><loc>\n http://localhost:8080/about/ \n</loc></url></urlset>";
        assert!(!is_index(set));
        assert_eq!(locs(set), ["http://localhost:8080/?p=1&x=2", "http://localhost:8080/about/"]);
    }
}

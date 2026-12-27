//! Reads the bookmark files of Chromium browsers.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{
    model::{Action, Icon, Item},
    text::{is_safe_url, normalise},
};

pub struct Bookmark {
    title: String,
    url: String,
    search: String,
}

/// Loads every bookmark below the given browser "User Data" folders. Unreadable files are skipped.
#[must_use]
pub fn load(browser_folders: &[PathBuf]) -> Vec<Bookmark> {
    let mut out = Vec::new();
    for profile in browser_folders
        .iter()
        .filter_map(|f| f.read_dir().ok())
        .flatten()
        .flatten()
    {
        load_file(&profile.path().join("Bookmarks"), &mut out);
    }
    out.sort_by(|a, b| a.url.cmp(&b.url));
    out.dedup_by(|a, b| a.url == b.url);
    out
}

fn load_file(path: &Path, out: &mut Vec<Bookmark>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(json) => {
            for root in json["roots"]
                .as_object()
                .into_iter()
                .flat_map(|r| r.values())
            {
                collect(root, out);
            }
        }
        Err(e) => log::warn!("cannot read {}: {e}", path.display()),
    }
}

fn collect(node: &Value, out: &mut Vec<Bookmark>) {
    if let (Some(title), Some(url)) = (node["name"].as_str(), node["url"].as_str())
        && is_safe_url(url)
    {
        out.push(Bookmark {
            search: format!(" {} {}", normalise(title), normalise(url)),
            title: title.to_owned(),
            url: url.to_owned(),
        });
    }
    for child in node["children"].as_array().into_iter().flatten() {
        collect(child, out);
    }
}

/// Every word must start a word in the title or address.
#[must_use]
pub fn search(bookmarks: &[Bookmark], query: &str) -> Vec<Item> {
    let query = normalise(query);
    if query.chars().count() < 2 {
        return Vec::new();
    }
    let words: Vec<String> = query.split(' ').map(|w| format!(" {w}")).collect();
    bookmarks
        .iter()
        .filter(|b| words.iter().all(|w| b.search.contains(w)))
        .take(10)
        .map(|b| Item {
            id: format!("url:{}", b.url),
            title: b.title.clone(),
            subtitle: b.url.clone(),
            icon: Icon::Symbol("bookmark"),
            action: Action::OpenUrl(b.url.clone()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_bookmarks_and_drops_unsafe_ones() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Default")).unwrap();
        std::fs::write(
            dir.path().join("Default/Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"name":"Bar","children":[
                {"name":"Rust Docs","url":"https://doc.rust-lang.org/"},
                {"name":"Folder","children":[{"name":"Bad","url":"javascript:alert(1)"}]}]},
                "version":1}}"#,
        )
        .unwrap();
        let all = load(&[dir.path().to_owned()]);
        assert_eq!(all.len(), 1);
        assert_eq!(search(&all, "docs ru")[0].title, "Rust Docs");
        assert!(search(&all, "bad").is_empty());
    }
}

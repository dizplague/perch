//! Text normalisation shared by every search.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Lowercases, strips accents and turns separators into single spaces.
#[must_use]
pub fn normalise(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.nfkd().filter(|c| !is_combining_mark(*c)) {
        if c.is_alphanumeric() || matches!(c, '+' | '#') {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// First letter of each word, also splitting `camelCase`: "Visual Studio Code" is `vsc`.
#[must_use]
pub fn initials(input: &str) -> String {
    let mut out = String::new();
    let mut previous = ' ';
    for c in input.nfkd().filter(|c| !is_combining_mark(*c)) {
        let starts_word = !previous.is_alphanumeric()
            || (previous.is_lowercase() && c.is_uppercase())
            || (previous.is_alphabetic() && c.is_numeric());
        if c.is_alphanumeric() && starts_word {
            out.extend(c.to_lowercase());
        }
        previous = c;
    }
    out
}

/// Escapes `LIKE` wildcards. Use with `ESCAPE '\'`.
#[must_use]
pub fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Percent-encodes everything except unreserved characters.
#[must_use]
pub fn url_encode(input: &str) -> String {
    use std::fmt::Write;
    input.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
        out
    })
}

/// Accepts `scheme:rest`, except for schemes that would run code or open local files.
#[must_use]
pub fn is_safe_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    // One letter would be a drive, as in `C:\tool.exe`.
    scheme.len() > 1
        && !rest.is_empty()
        && !url.chars().any(char::is_control)
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && !["file", "javascript", "vbscript", "data", "shell"]
            .contains(&scheme.to_ascii_lowercase().as_str())
}

/// One line, shortened for display.
#[must_use]
pub fn preview(input: &str, max: usize) -> String {
    // Look at a bounded prefix only: clips can be megabytes long.
    let mut out = String::new();
    for word in input
        .char_indices()
        .nth(max * 8)
        .map_or(input, |(i, _)| &input[..i])
        .split_whitespace()
    {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.chars().count() > max {
        out = out.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_accents_and_separators() {
        assert_eq!(normalise("  Café_Menu-2.PDF "), "cafe menu 2 pdf");
        assert_eq!(normalise("Notepad++"), "notepad++");
    }

    #[test]
    fn finds_initials() {
        assert_eq!(initials("Visual Studio Code"), "vsc");
        assert_eq!(initials("PowerShell 7"), "ps7");
    }

    #[test]
    fn encodes_urls() {
        assert_eq!(url_encode("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }

    #[test]
    fn rejects_urls_that_could_run_code() {
        assert!(is_safe_url("https://example.com"));
        assert!(is_safe_url("ms-settings:display"));
        for bad in [
            "C:\\a.exe",
            "file:///c:/a.exe",
            "JavaScript:1",
            "notepad",
            "\\\\srv\\a.exe",
            "shell:startup",
        ] {
            assert!(!is_safe_url(bad), "{bad}");
        }
    }

    #[test]
    fn previews_are_short_single_lines() {
        assert_eq!(preview("a\n\n b\tc", 10), "a b c");
        assert_eq!(preview("abcdefgh", 4), "abc…");
    }
}

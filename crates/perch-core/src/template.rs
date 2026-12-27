//! `{placeholder}` expansion for snippets and workflow steps.

use std::collections::BTreeMap;

use chrono::{DateTime, Local};

#[derive(Default)]
pub struct Context<'a> {
    pub query: &'a str,
    pub clipboard: Option<&'a str>,
    pub variables: Option<&'a BTreeMap<String, String>>,
}

/// Replaces known placeholders in one pass. Inserted text is never expanded again.
#[must_use]
pub fn expand(template: &str, context: &Context, now: DateTime<Local>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let value = rest
            .find('}')
            .and_then(|end| Some((end, lookup(&rest[1..end], context, now)?)));
        if let Some((end, value)) = value {
            out.push_str(&value);
            rest = &rest[end + 1..];
        } else {
            out.push('{');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn lookup(name: &str, context: &Context, now: DateTime<Local>) -> Option<String> {
    Some(match name {
        "query" => context.query.to_owned(),
        "clipboard" => context.clipboard.unwrap_or_default().to_owned(),
        "date" => now.format("%Y-%m-%d").to_string(),
        "time" => now.format("%H:%M").to_string(),
        "datetime" => now.format("%Y-%m-%d %H:%M").to_string(),
        _ => {
            let name = name.strip_prefix("var:")?;
            context.variables?.get(name).cloned().unwrap_or_default()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn expands_once_and_keeps_unknown_braces() {
        let now = Local.with_ymd_and_hms(2026, 3, 4, 5, 6, 0).unwrap();
        let variables = BTreeMap::from([("x".to_owned(), "{date}".to_owned())]);
        let context = Context {
            query: "hi",
            clipboard: None,
            variables: Some(&variables),
        };
        assert_eq!(
            expand("{query} {date} {time} {var:x} { {nope} {", &context, now),
            "hi 2026-03-04 05:06 {date} { {nope} {"
        );
    }
}

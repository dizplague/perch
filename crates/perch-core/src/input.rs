//! Interprets global key presses. Nothing here is stored or logged.

use std::time::Duration;

use crate::settings::DoubleTapKey;

/// A key press reported by the platform hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyInput {
    Char(char),
    Backspace,
    ModifierDown(DoubleTapKey),
    ModifierUp(DoubleTapKey),
    /// A click, an arrow key, a shortcut, or a switch to another window.
    Interrupt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expansion {
    pub snippet: i64,
    /// How many typed characters to remove.
    pub typed: usize,
}

/// A rolling buffer no longer than the longest snippet keyword.
#[derive(Default)]
pub struct SnippetMatcher {
    /// Longest first, so `;mail2` wins over `ail2`.
    keywords: Vec<(Vec<char>, i64)>,
    typed: Vec<char>,
}

impl SnippetMatcher {
    pub fn set_keywords(&mut self, keywords: impl IntoIterator<Item = (String, i64)>) {
        self.keywords = keywords
            .into_iter()
            .filter(|(k, _)| !k.is_empty())
            .map(|(k, id)| (k.chars().collect(), id))
            .collect();
        self.keywords
            .sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
        self.typed.clear();
    }

    pub fn feed(&mut self, key: KeyInput) -> Option<Expansion> {
        match key {
            KeyInput::Char(c) => self.typed.push(c),
            KeyInput::Backspace => {
                self.typed.pop();
                return None;
            }
            KeyInput::Interrupt => {
                self.typed.clear();
                return None;
            }
            KeyInput::ModifierDown(_) | KeyInput::ModifierUp(_) => return None,
        }
        let longest = self.keywords.first().map_or(0, |(k, _)| k.len());
        let excess = self.typed.len().saturating_sub(longest);
        self.typed.drain(..excess);
        let (keyword, snippet) = self
            .keywords
            .iter()
            .find(|(k, _)| self.typed.ends_with(k))?;
        let expansion = Expansion {
            snippet: *snippet,
            typed: keyword.len(),
        };
        self.typed.clear();
        Some(expansion)
    }
}

const DOUBLE_TAP: Duration = Duration::from_millis(350);

/// Detects two quick presses of a modifier with nothing in between.
#[derive(Default)]
pub struct DoubleTap {
    down: Option<Duration>,
    tapped: Option<Duration>,
}

impl DoubleTap {
    /// `at` is any steadily increasing time.
    pub fn feed(&mut self, wanted: DoubleTapKey, key: KeyInput, at: Duration) -> bool {
        match key {
            KeyInput::ModifierDown(k) if k == wanted => {
                // Holding a key repeats the press; only the first one counts.
                self.down.get_or_insert(at);
            }
            KeyInput::ModifierUp(k) if k == wanted => {
                let Some(down) = self.down.take() else {
                    return false;
                };
                if at.saturating_sub(down) > DOUBLE_TAP {
                    self.tapped = None;
                    return false;
                }
                if self
                    .tapped
                    .take()
                    .is_some_and(|t| down.saturating_sub(t) <= DOUBLE_TAP)
                {
                    return true;
                }
                self.tapped = Some(at);
            }
            _ => *self = Self::default(),
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyInput::{Backspace, Char, Interrupt, ModifierDown, ModifierUp};

    fn matcher() -> SnippetMatcher {
        let mut m = SnippetMatcher::default();
        m.set_keywords([
            (";em".into(), 1),
            ("x;em".into(), 2),
            (String::new(), 3),
            (";é".into(), 4),
        ]);
        m
    }

    fn feed(m: &mut SnippetMatcher, text: &str) -> Option<Expansion> {
        text.chars().filter_map(|c| m.feed(Char(c))).last()
    }

    #[test]
    fn matches_the_longest_keyword() {
        let mut m = matcher();
        assert_eq!(
            feed(&mut m, "hello ;em"),
            Some(Expansion {
                snippet: 1,
                typed: 3
            })
        );
        assert_eq!(
            feed(&mut m, "x;em"),
            Some(Expansion {
                snippet: 2,
                typed: 4
            })
        );
        assert_eq!(
            feed(&mut m, ";é"),
            Some(Expansion {
                snippet: 4,
                typed: 2
            })
        );
    }

    #[test]
    fn corrections_and_interruptions_are_respected() {
        let mut m = matcher();
        feed(&mut m, ";ex");
        m.feed(Backspace);
        assert!(m.feed(Char('m')).is_some());
        feed(&mut m, ";e");
        m.feed(Interrupt);
        assert!(m.feed(Char('m')).is_none());
    }

    #[test]
    fn buffer_stays_as_short_as_the_longest_keyword() {
        let mut m = matcher();
        feed(&mut m, &"a".repeat(500));
        assert_eq!(m.typed.len(), 4);
    }

    #[test]
    fn double_tap_needs_two_quick_clean_taps() {
        let ctrl = DoubleTapKey::Ctrl;
        let run = |keys: &[(KeyInput, u64)]| {
            let mut d = DoubleTap::default();
            keys.iter()
                .any(|(k, t)| d.feed(ctrl, *k, Duration::from_millis(*t)))
        };
        let (down, up) = (ModifierDown(ctrl), ModifierUp(ctrl));
        assert!(run(&[(down, 0), (up, 50), (down, 150), (up, 200)]));
        assert!(!run(&[(down, 0), (up, 50), (down, 900), (up, 950)]));
        assert!(!run(&[
            (down, 0),
            (Char('c'), 20),
            (up, 50),
            (down, 100),
            (up, 120)
        ]));
        assert!(!run(&[
            (down, 0),
            (down, 300),
            (up, 600),
            (down, 650),
            (up, 700)
        ]));
    }
}

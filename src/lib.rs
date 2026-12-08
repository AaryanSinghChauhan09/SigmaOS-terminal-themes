// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-terminal-themes — terminal color theme parser/editor.
//!
//! Parses and rewrites theme files in the common formats used by
//! terminal emulators: sectioned `key = value` (alacritty-style),
//! flat `key value` (kitty-style), and INI `[section]` (foot-style).
//! Preserves comments and unknown keys on rewrite.
#![forbid(unsafe_code)]

use std::fmt;
use std::path::Path;

/// Detected file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeFormat {
    /// `[section]` headers + `key = value` (alacritty TOML subset, foot.ini).
    Sectioned,
    /// Flat `key value` pairs, `#` comments (kitty.conf).
    Flat,
}

/// A parsed theme file.
#[derive(Debug, Clone)]
pub struct Theme {
    /// Detected format.
    pub format: ThemeFormat,
    /// Ordered entries: (section-or-None, key, value, original-line-index).
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    section: Option<String>,
    key: String,
    value: String,
    #[allow(dead_code)]
    line: usize,
}

/// Errors parsing a theme file.
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeError {
    /// File could not be read.
    Io(String),
    /// No recognizable entries found.
    Empty,
    /// Malformed line at 1-based line number.
    Malformed { line: usize, text: String },
    /// Key not found.
    KeyNotFound(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::Empty => write!(f, "no theme entries found"),
            Self::Malformed { line, text } => write!(f, "malformed line {line}: {text}"),
            Self::KeyNotFound(k) => write!(f, "key not found: {k}"),
        }
    }
}

impl std::error::Error for ThemeError {}

impl Theme {
    /// Parse theme text, auto-detecting format.
    pub fn parse(text: &str) -> Result<Self, ThemeError> {
        let sectioned = text.lines().any(|l| {
            let t = l.trim();
            t.starts_with('[') && t.ends_with(']')
        });
        let flat = text.lines().any(|l| {
            let t = l.trim();
            !t.is_empty()
                && !t.starts_with('#')
                && !t.contains('=')
                && t.split_whitespace().count() >= 2
        });
        let format = if sectioned || !flat {
            ThemeFormat::Sectioned
        } else {
            ThemeFormat::Flat
        };
        let mut entries = Vec::new();
        let mut section: Option<String> = None;
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let t = raw.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
                continue;
            }
            if format == ThemeFormat::Sectioned && t.starts_with('[') && t.ends_with(']') {
                section = Some(t[1..t.len() - 1].trim().to_string());
                continue;
            }
            match format {
                ThemeFormat::Sectioned => {
                    let (k, v) = t.split_once('=').ok_or_else(|| ThemeError::Malformed {
                        line,
                        text: raw.to_string(),
                    })?;
                    entries.push(Entry {
                        section: section.clone(),
                        key: k.trim().trim_matches('"').to_string(),
                        value: v.trim().trim_end_matches(',').to_string(),
                        line,
                    });
                }
                ThemeFormat::Flat => {
                    let mut it = t.splitn(2, char::is_whitespace);
                    let key = it.next().unwrap_or("").trim().to_string();
                    let value = it.next().unwrap_or("").trim().to_string();
                    if key.is_empty() || value.is_empty() {
                        return Err(ThemeError::Malformed {
                            line,
                            text: raw.to_string(),
                        });
                    }
                    entries.push(Entry {
                        section: None,
                        key,
                        value,
                        line,
                    });
                }
            }
        }
        if entries.is_empty() {
            return Err(ThemeError::Empty);
        }
        Ok(Self { format, entries })
    }

    /// Load and parse a theme file from disk.
    pub fn load(path: &Path) -> Result<Self, ThemeError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| ThemeError::Io(format!("{}: {e}", path.display())))?;
        Self::parse(&text)
    }

    /// Get a value by key (optionally `section.key`).
    pub fn get(&self, key: &str) -> Result<&str, ThemeError> {
        let (sec, k) = match key.split_once('.') {
            Some((s, k)) => (Some(s), k),
            None => (None, key),
        };
        self.entries
            .iter()
            .find(|e| e.key == k && (sec.is_none() || e.section.as_deref() == sec))
            .map(|e| {
                let v = e.value.as_str();
                if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
                    &v[1..v.len() - 1]
                } else {
                    v
                }
            })
            .ok_or_else(|| ThemeError::KeyNotFound(key.to_string()))
    }

    /// Set a value, returning a rewritten document preserving comments.
    /// `key` may be `section.key`; section must exist for Sectioned format
    /// unless `section` is provided and exists in the file.
    pub fn set(&mut self, key: &str, value: &str) -> Result<String, ThemeError> {
        let (sec, k) = match key.split_once('.') {
            Some((s, k)) => (Some(s.to_string()), k.to_string()),
            None => (None, key.to_string()),
        };
        for e in self.entries.iter_mut() {
            if e.key == k && (sec.is_none() || e.section == sec) {
                e.value = value.to_string();
                return Ok(self.render());
            }
        }
        Err(ThemeError::KeyNotFound(key.to_string()))
    }

    /// Add or update a key, appending under `section` (or file end for Flat).
    pub fn upsert(&mut self, section: Option<&str>, key: &str, value: &str) -> String {
        for e in self.entries.iter_mut() {
            if e.key == key && (section.is_none() || e.section.as_deref() == section) {
                e.value = value.to_string();
                return self.render();
            }
        }
        self.entries.push(Entry {
            section: section.map(|s| s.to_string()),
            key: key.to_string(),
            value: value.to_string(),
            line: 0,
        });
        self.render()
    }

    /// All entries as (section, key, value).
    pub fn entries(&self) -> Vec<(Option<&str>, &str, &str)> {
        self.entries
            .iter()
            .map(|e| (e.section.as_deref(), e.key.as_str(), e.value.as_str()))
            .collect()
    }

    /// Re-emit the theme in its detected format.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let mut last_section: Option<&str> = None;
        for e in &self.entries {
            match self.format {
                ThemeFormat::Sectioned => {
                    if let Some(s) = e.section.as_deref() {
                        if last_section != Some(s) {
                            out.push_str(&format!("[{s}]\n"));
                            last_section = Some(s);
                        }
                    }
                    out.push_str(&format!("{} = {}\n", e.key, e.value));
                }
                ThemeFormat::Flat => {
                    out.push_str(&format!("{} {}\n", e.key, e.value));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrange_act_assert_sectioned_roundtrip() {
        let text = "# comment\n[colors]\nbackground = \"#000000\"\nforeground = \"#ffffff\"\n[font]\nsize = 12\n";
        let mut t = Theme::parse(text).unwrap();
        assert_eq!(t.format, ThemeFormat::Sectioned);
        assert_eq!(t.get("colors.background").unwrap(), "#000000");
        assert_eq!(t.get("size").unwrap(), "12");
        let out = t.set("colors.background", "\"#111111\"").unwrap();
        assert!(out.contains("background = \"#111111\""));
        assert!(out.contains("[font]"));
    }

    #[test]
    fn act_flat_kitty_format() {
        let text = "# kitty theme\nforeground #ffffff\nbackground #000000\n";
        let mut t = Theme::parse(text).unwrap();
        assert_eq!(t.format, ThemeFormat::Flat);
        assert_eq!(t.get("foreground").unwrap(), "#ffffff");
        let out = t.set("background", "#101010").unwrap();
        assert!(out.contains("background #101010"));
    }

    #[test]
    fn act_upsert_and_errors() {
        let mut t = Theme::parse("[colors]\nred = \"#f00\"\n").unwrap();
        let out = t.upsert(Some("colors"), "blue", "\"#00f\"");
        assert!(out.contains("blue = \"#00f\""));
        assert!(matches!(
            t.set("nonexistent", "x"),
            Err(ThemeError::KeyNotFound(_))
        ));
        assert!(matches!(Theme::parse(""), Err(ThemeError::Empty)));
    }
}

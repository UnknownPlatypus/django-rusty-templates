use std::borrow::Cow;

use dtl_lexer::python_compat::is_whitespace;
use num_bigint::BigInt;
use pyo3::prelude::*;
use pyo3::types::PyInt;

/// The characters `textwrap` breaks lines on.
pub const fn is_textwrap_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0b' | '\x0c' | '\r' | ' ')
}

/// Parse an integer like Python's `int()`.
pub fn parse_int(py: Python<'_>, s: &str) -> Option<BigInt> {
    // `int()` takes any Unicode decimal digit, and Rust has no table of them.
    if s.contains(|c: char| !c.is_ascii() && c.is_numeric()) {
        return py.get_type::<PyInt>().call1((s,)).ok()?.extract().ok();
    }
    // Unlike `str.strip`, `int()` leaves U+001C to U+001F in place.
    let s = s.trim_matches(|c| is_whitespace(c) && !matches!(c, '\x1c'..='\x1f'));
    // `BigInt` skips every underscore after the first digit, `int()` wants a digit on both sides.
    if s.ends_with('_') || s.contains("__") {
        return None;
    }
    s.parse().ok()
}

/// Split lines like Python's `str.splitlines`.
pub fn splitlines(text: &str) -> Splitlines<'_> {
    Splitlines { rest: text }
}

pub struct Splitlines<'t> {
    rest: &'t str,
}

impl<'t> Iterator for Splitlines<'t> {
    type Item = &'t str;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let mut chars = self.rest.char_indices().peekable();
        while let Some((index, c)) = chars.next() {
            let mut end = index + c.len_utf8();
            match c {
                '\r' => {
                    if let Some((_, '\n')) = chars.peek() {
                        end += 1;
                    }
                }
                '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}'
                | '\u{2029}' => {}
                _ => continue,
            }
            let line = &self.rest[..index];
            self.rest = &self.rest[end..];
            return Some(line);
        }
        let line = self.rest;
        self.rest = "";
        Some(line)
    }
}

/// Expand tabs like Python's `str.expandtabs`.
pub fn expand_tabs(line: &str) -> Cow<'_, str> {
    if !line.contains('\t') {
        return Cow::Borrowed(line);
    }
    let mut expanded = String::with_capacity(line.len() * 2);
    let mut column = 0;
    for c in line.chars() {
        if c == '\t' {
            let spaces = 8 - column % 8;
            expanded.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            expanded.push(c);
            column += 1;
        }
    }
    Cow::Owned(expanded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_int_matches_python_int() {
        use proptest::prelude::*;

        Python::initialize();
        let strategy = prop_oneof![
            "[ \t\u{1c}\u{1f}\u{85}\u{a0}]{0,2}[+-]{0,2}[0-9_\u{663}\u{bd}]{0,6}[ \n\u{1c}\u{3000}]{0,2}",
            any::<String>(),
        ];
        proptest!(|(s in strategy)| {
            Python::attach(|py| {
                let int = py.get_type::<PyInt>();
                let expected: Option<BigInt> = int.call1((&s,)).ok().map(|n| n.extract().unwrap());
                prop_assert_eq!(parse_int(py, &s), expected);
                Ok(())
            })?;
        });
    }
}

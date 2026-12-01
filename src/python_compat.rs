use std::borrow::Cow;

/// Format a float like Python's `str(float)`.
pub fn float_to_string(f: f64) -> String {
    if f.is_nan() {
        return "nan".to_string();
    }
    // `{:?}` picks Python's digits and notation, but rounds exact ties up.
    let shortest = format!("{f:?}");
    let fraction = shortest
        .split_once('.')
        .map_or("", |(_, fraction)| fraction);
    let precision = fraction.find('e').unwrap_or(fraction.len());
    // A fixed precision rounds ties to even like Python.
    let nearest = if shortest.contains('e') {
        format!("{f:.precision$e}")
    } else {
        format!("{f:.precision$}")
    };
    let repr = if nearest.parse() == Ok(f) {
        nearest
    } else {
        shortest
    };
    match repr.split_once('e') {
        Some((mantissa, exponent)) => {
            let exponent: i32 = exponent.parse().expect("the exponent is an integer");
            format!("{mantissa}e{exponent:+03}")
        }
        None => repr,
    }
}

/// The characters `textwrap` breaks lines on.
pub const fn is_textwrap_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0b' | '\x0c' | '\r' | ' ')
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

    use pyo3::prelude::*;
    use pyo3::types::PyFloat;

    #[test]
    fn test_float_to_string_matches_python() {
        use proptest::prelude::*;

        Python::initialize();
        // Exact ties are odd multiples of a power of two, and powers of two have uneven neighbours.
        let tie_prone = (any::<u32>(), 0..32u32, 0..64i32)
            .prop_map(|(k, shift, n)| f64::from(k >> shift) * 2f64.powi(-n));
        proptest!(|(f in prop_oneof![any::<f64>(), tie_prone])| {
            Python::attach(|py| {
                let expected = PyFloat::new(py, f).str().unwrap().to_string();
                prop_assert_eq!(float_to_string(f), expected);
                Ok(())
            })?;
        });
    }
}

use std::borrow::Cow;

/// Format a float like Python's `str(float)`.
pub fn float_to_string(f: f64) -> String {
    if f.is_nan() {
        return "nan".to_string();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let sign = if f.is_sign_negative() { "-" } else { "" };
    let f = f.abs();
    // `{:e}` finds the shortest digit count but rounds exact ties up,
    // `{:.N$e}` rounds them to even like Python, so redo the digits at that precision.
    let shortest = format!("{f:e}");
    let mantissa_len = shortest
        .find('e')
        .expect("scientific notation has an exponent");
    // Digits after the mantissa's point: 2 for "7.25", 0 for "5".
    let precision = mantissa_len.saturating_sub(2);
    let nearest = format!("{f:.precision$e}");
    let scientific = if nearest.parse() == Ok(f) {
        nearest
    } else {
        shortest
    };
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("scientific notation has an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is an integer");
    if !(-4..16).contains(&exponent) {
        return format!("{sign}{mantissa}e{exponent:+03}");
    }
    let digits = mantissa.replace('.', "");
    match usize::try_from(exponent + 1) {
        Ok(point @ 1..) if digits.len() <= point => format!("{sign}{digits:0<point$}.0"),
        Ok(point @ 1..) => format!("{sign}{}.{}", &digits[..point], &digits[point..]),
        _ => {
            let width = digits.len() + exponent.unsigned_abs() as usize - 1;
            format!("{sign}0.{digits:0>width$}")
        }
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
        // Exact ties between two shortest candidates need few fractional bits.
        let tie_prone = (0.0..16.0, 0..8).prop_map(|(exponent, bits): (f64, i32)| {
            let scale = f64::from(1 << bits);
            (10f64.powf(exponent) * scale).round() / scale
        });
        proptest!(|(f in prop_oneof![any::<f64>(), tie_prone])| {
            Python::attach(|py| {
                let expected = PyFloat::new(py, f).str().unwrap().to_string();
                prop_assert_eq!(float_to_string(f), expected);
                Ok(())
            })?;
        });
    }
}

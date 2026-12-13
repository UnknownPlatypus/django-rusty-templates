use memchr::memchr2_iter;

use crate::python_compat::trim;
use crate::types::{At, TemplateString};
use crate::{DelimitedToken, END_TAG_LEN, START_TAG_LEN};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Text,
    Variable,
    Tag,
    Comment,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub at: At,
}

impl Token {
    const fn new(kind: TokenKind, at: At) -> Self {
        Self { kind, at }
    }
}

impl DelimitedToken for Token {
    fn trimmed_at(&self) -> At {
        if matches!(self.kind, TokenKind::Text) {
            self.at
        } else {
            let (start, len) = self.at;
            let start = start + START_TAG_LEN;
            let len = len - START_TAG_LEN - END_TAG_LEN;
            (start, len)
        }
    }
}

impl<'t> Token {
    pub fn content(&self, template: TemplateString<'t>) -> &'t str {
        template.content(self.trimmed_at())
    }
}

pub struct Lexer<'t> {
    template: TemplateString<'t>,
    rest: &'t str,
    offset: usize,
    verbatim: Option<&'t str>,
    next_tag: Option<(TokenKind, usize)>,
    // Indexed by `TokenKind`: start tags of that kind before this offset have no end tag on their line.
    // Searching again from each of them would make lexing quadratic.
    unclosed_before: [usize; 4],
}

impl<'t> Lexer<'t> {
    pub fn new(template: TemplateString<'t>) -> Self {
        Self {
            template,
            rest: template.0,
            offset: 0,
            verbatim: None,
            next_tag: None,
            unclosed_before: [0; 4],
        }
    }

    fn closed_tag_at(&mut self, start: usize) -> Option<(TokenKind, usize)> {
        let (kind, end_byte) = match self.rest.get(start..start + START_TAG_LEN)? {
            "{{" => (TokenKind::Variable, b'}'),
            "{%" => (TokenKind::Tag, b'%'),
            "{#" => (TokenKind::Comment, b'#'),
            _ => return None,
        };
        let unclosed_before = &mut self.unclosed_before[kind as usize];
        let offset = self.offset + start;
        if offset < *unclosed_before {
            return None;
        }
        let content = &self.rest.as_bytes()[start + START_TAG_LEN..];
        // TODO: ignore newline when support for Django 6.1 is targeted
        let stop = memchr2_iter(b'}', b'\n', content)
            .find(|&n| content[n] == b'\n' || (n > 0 && content[n - 1] == end_byte));
        let Some(n) = stop.filter(|&n| content[n] == b'}') else {
            // Start tags before the newline or the end of the template are unclosed too.
            *unclosed_before = offset + START_TAG_LEN + stop.unwrap_or(content.len());
            return None;
        };
        Some((kind, START_TAG_LEN + n + 1))
    }

    fn lex_text_or_tag(&mut self) -> Token {
        let rest = self.rest;
        let (kind, len) = if let Some(tag) = self.next_tag.take() {
            tag
        } else {
            let tag = rest
                .match_indices('{')
                .find_map(|(start, _)| Some((start, self.closed_tag_at(start)?)));
            match tag {
                Some((0, tag)) => tag,
                Some((start, tag)) => {
                    self.next_tag = Some(tag);
                    (TokenKind::Text, start)
                }
                None => (TokenKind::Text, rest.len()),
            }
        };
        let token = Token::new(kind, (self.offset, len));
        self.rest = &rest[len..];
        self.offset += len;
        token
    }

    fn lex_verbatim(&mut self, verbatim: &'t str) -> Token {
        let token = self.lex_text_or_tag();
        if token.kind == TokenKind::Tag
            && trim(token.content(self.template)).strip_prefix("end") == Some(verbatim)
        {
            self.verbatim = None;
            return token;
        }
        Token::new(TokenKind::Text, token.at)
    }
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        Some(match self.verbatim {
            None => {
                let token = self.lex_text_or_tag();
                if token.kind == TokenKind::Tag {
                    let verbatim = trim(token.content(self.template));
                    if verbatim == "verbatim" || verbatim.starts_with("verbatim ") {
                        self.verbatim = Some(verbatim);
                    }
                }
                token
            }
            Some(verbatim) => self.lex_verbatim(verbatim),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trimmed_at_doesnt_panic() {
        let trimmed_at = |kind, at| Token::new(kind, at).trimmed_at();
        assert_eq!(trimmed_at(TokenKind::Text, (34, 1)), (34, 1));
        assert_eq!(trimmed_at(TokenKind::Text, (34, 20)), (34, 20));
        assert_eq!(trimmed_at(TokenKind::Tag, (34, 5)), (36, 1));
        assert_eq!(trimmed_at(TokenKind::Variable, (34, 5)), (36, 1));
        assert_eq!(trimmed_at(TokenKind::Comment, (34, 5)), (36, 1));
    }
}

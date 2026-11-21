use memchr::memchr2_iter;

use crate::python_compat::trim;
use crate::types::{At, TemplateString};
use crate::{DelimitedToken, END_TAG_LEN, START_TAG_LEN};

#[derive(Clone, Copy)]
enum EndTag {
    Variable,
    Tag,
    Comment,
}

#[derive(Debug, PartialEq, Eq)]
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
    fn text(at: At) -> Self {
        Self {
            at,
            kind: TokenKind::Text,
        }
    }

    fn variable(at: At) -> Self {
        Self {
            at,
            kind: TokenKind::Variable,
        }
    }

    fn tag(at: At) -> Self {
        Self {
            at,
            kind: TokenKind::Tag,
        }
    }

    fn comment(at: At) -> Self {
        Self {
            at,
            kind: TokenKind::Comment,
        }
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
    // Indexed by `EndTag`: start tags of that kind before this offset have no end tag on their line.
    // Searching again from each of them would make lexing quadratic.
    unclosed_before: [usize; 3],
}

impl<'t> Lexer<'t> {
    pub fn new(template: TemplateString<'t>) -> Self {
        Self {
            template,
            rest: template.0,
            offset: 0,
            verbatim: None,
            unclosed_before: [0; 3],
        }
    }

    /// The variable, tag or comment starting at `rest[start..]`, if it is closed on its line.
    fn closed_tag_at(&mut self, start: usize) -> Option<Token> {
        let (end_tag, end_byte) = match self.rest.get(start..start + START_TAG_LEN)? {
            "{{" => (EndTag::Variable, b'}'),
            "{%" => (EndTag::Tag, b'%'),
            "{#" => (EndTag::Comment, b'#'),
            _ => return None,
        };
        let unclosed_before = &mut self.unclosed_before[end_tag as usize];
        let offset = self.offset + start;
        if offset < *unclosed_before {
            return None;
        }
        let content = &self.rest.as_bytes()[start + START_TAG_LEN..];
        // The newline can be ignored if https://code.djangoproject.com/ticket/35899 lands
        let stop = memchr2_iter(b'}', b'\n', content)
            .find(|&n| content[n] == b'\n' || (n > 0 && content[n - 1] == end_byte));
        let Some(n) = stop.filter(|&n| content[n] == b'}') else {
            // Start tags before the newline or the end of the template are unclosed too.
            *unclosed_before = offset + START_TAG_LEN + stop.unwrap_or(content.len());
            return None;
        };
        let at = (offset, START_TAG_LEN + n + 1);
        Some(match end_tag {
            EndTag::Variable => Token::variable(at),
            EndTag::Tag => Token::tag(at),
            EndTag::Comment => Token::comment(at),
        })
    }

    fn lex_text_or_tag(&mut self) -> Token {
        let rest = self.rest;
        let tag = rest
            .match_indices('{')
            .find_map(|(start, _)| self.closed_tag_at(start));
        let token = match tag {
            Some(tag) if tag.at.0 == self.offset => tag,
            // Text runs up to the first closed tag, which the next call finds again.
            Some(tag) => Token::text((self.offset, tag.at.0 - self.offset)),
            None => Token::text((self.offset, rest.len())),
        };
        self.rest = &rest[token.at.1..];
        self.offset += token.at.1;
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
        Token::text(token.at)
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
        assert_eq!(Token::text((34, 1)).trimmed_at(), (34, 1));
        assert_eq!(Token::text((34, 20)).trimmed_at(), (34, 20));
        assert_eq!(Token::tag((34, 5)).trimmed_at(), (36, 1));
        assert_eq!(Token::variable((34, 5)).trimmed_at(), (36, 1));
        assert_eq!(Token::comment((34, 5)).trimmed_at(), (36, 1));
    }
}

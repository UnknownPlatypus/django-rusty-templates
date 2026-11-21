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
    byte: usize,
    verbatim: Option<&'t str>,
    // Indexed by `EndTag`: start tags of that kind before this byte have no end tag on their line.
    // Searching again from each of them would make lexing quadratic.
    unclosed_before: [usize; 3],
}

impl<'t> Lexer<'t> {
    pub fn new(template: TemplateString<'t>) -> Self {
        Self {
            template,
            rest: template.0,
            byte: 0,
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
        let byte = self.byte + start;
        if byte < *unclosed_before {
            return None;
        }
        let content = &self.rest.as_bytes()[start + START_TAG_LEN..];
        // The newline can be ignored if https://code.djangoproject.com/ticket/35899 lands
        let stop = memchr2_iter(b'}', b'\n', content)
            .find(|&n| content[n] == b'\n' || (n > 0 && content[n - 1] == end_byte));
        let Some(n) = stop.filter(|&n| content[n] == b'}') else {
            // Start tags before the newline or the end of the template are unclosed too.
            *unclosed_before = byte + START_TAG_LEN + stop.unwrap_or(content.len());
            return None;
        };
        let at = (byte, START_TAG_LEN + n + 1);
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
            Some(tag) if tag.at.0 == self.byte => tag,
            // Text runs up to the first closed tag, which the next call finds again.
            Some(tag) => Token::text((self.byte, tag.at.0 - self.byte)),
            None => Token::text((self.byte, rest.len())),
        };
        self.rest = &rest[token.at.1..];
        self.byte += token.at.1;
        token
    }

    fn lex_verbatim(&mut self, verbatim: &'t str) -> Token {
        self.verbatim = None;
        // Lex tokens as usual, like Django, so a variable or comment spanning the end tag hides it.
        let start = self.byte;
        while !self.rest.is_empty() {
            let (byte, rest) = (self.byte, self.rest);
            let token = self.lex_text_or_tag();
            if token.kind == TokenKind::Tag
                && trim(token.content(self.template)).strip_prefix("end") == Some(verbatim)
            {
                if byte == start {
                    return token;
                }
                (self.byte, self.rest) = (byte, rest);
                break;
            }
        }
        Token::text((start, self.byte - start))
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

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    fn arb_template() -> impl Strategy<Value = String> {
        // Need a custom strategy because uniformly random strings would almost never contain a closed tag.
        // Simplest fragments first, because shrinking goes toward the start of the list.
        // See https://altsysrq.github.io/proptest-book/proptest/tutorial/shrinking-basics.html
        let fragment = prop::sample::select(vec![
            "x",
            "é",
            " ",
            "\n",
            "{",
            "}",
            "%",
            "#",
            "{{",
            "}}",
            "{%",
            "%}",
            "{#",
            "#}",
            "{% verbatim %}",
            "{% endverbatim %}",
            "{% verbatim x %}",
            "{% endverbatim x %}",
        ]);
        prop::collection::vec(fragment, 0..=40).prop_map(|fragments| fragments.concat())
    }

    fn lex(template: &str) -> Vec<Token> {
        Lexer::new(template.into()).collect()
    }

    // A tag is an opener, then its first closer on the same line.
    fn tag_at(template: &str, start: usize) -> Option<Token> {
        let line = template.get(start..)?.split('\n').next()?;
        let (kind, closer) = match line.get(..START_TAG_LEN)? {
            "{%" => (TokenKind::Tag, "%}"),
            "{{" => (TokenKind::Variable, "}}"),
            "{#" => (TokenKind::Comment, "#}"),
            _ => return None,
        };
        let content_len = line[START_TAG_LEN..].find(closer)?;
        let at = (start, START_TAG_LEN + content_len + END_TAG_LEN);
        Some(Token { kind, at })
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            timeout: 1000, // See https://altsysrq.github.io/proptest-book/proptest/forking.html
            ..ProptestConfig::with_cases(4096)
        })]

        #[test]
        fn tokens_are_contiguous_non_empty_and_cover_the_template(template in arb_template()) {
            let mut end = 0;
            for token in lex(&template) {
                let (start, len) = token.at;
                prop_assert_eq!(start, end);
                prop_assert!(len > 0);
                end += len;
            }
            prop_assert_eq!(end, template.len());
        }

        #[test]
        fn non_text_token_is_the_tag_at_its_start(template in arb_template()) {
            for token in lex(&template) {
                if token.kind != TokenKind::Text {
                    prop_assert_eq!(tag_at(&template, token.at.0), Some(token));
                }
            }
        }

        #[test]
        fn no_tag_starts_inside_a_text_token_outside_verbatim(template in arb_template()) {
            let mut in_verbatim = false;
            for token in lex(&template) {
                if token.kind == TokenKind::Tag {
                    let content = token.content(template.as_str().into()).trim();
                    in_verbatim = content == "verbatim" || content.starts_with("verbatim ");
                } else if !in_verbatim && token.kind == TokenKind::Text {
                    let (start, len) = token.at;
                    for at in start..start + len {
                        prop_assert_eq!(tag_at(&template, at), None);
                    }
                }
            }
        }

        #[test]
        fn verbatim_block_content_is_a_single_text_token(content in arb_template()) {
            let open = "{% verbatim block %}";
            // The newline keeps an unclosed `{%` in the content from swallowing the end tag.
            let text = format!("{content}\n");
            let close = "{% endverbatim block %}";
            let template = format!("{open}{text}{close}");
            let expected = [
                Token::tag((0, open.len())),
                Token::text((open.len(), text.len())),
                Token::tag((open.len() + text.len(), close.len())),
            ];
            prop_assert_eq!(lex(&template), expected);
        }
    }
}

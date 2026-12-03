use crate::common::{
    LexerError, lex_numeric, lex_text, lex_translated, lex_variable, text_content_at,
    translated_text_content_at,
};
use crate::python_compat::{NextChar, trim_start};
use crate::tag::TagParts;
use crate::types::{At, TemplateString};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagElementKind {
    Numeric,
    Text,
    TranslatedText,
    Variable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagElementToken {
    pub at: At,
    pub kind: TagElementKind,
}

/// Lex one tag argument, up to the start of the next one.
///
/// A string followed by filters is lexed as a `Variable`, e.g. `"foo"|upper`.
pub fn lex_tag_element(
    rest: &str,
    offset: usize,
) -> Result<(TagElementKind, At, &str, usize), LexerError> {
    let mut chars = rest.chars();
    let (kind, (at, rest, offset)) = match chars.next() {
        Some('_') if chars.next() == Some('(') => (
            TagElementKind::TranslatedText,
            lex_translated(rest, offset, &mut chars)?,
        ),
        Some(quote @ ('"' | '\'')) => (
            TagElementKind::Text,
            lex_text(rest, offset, &mut chars, quote)?,
        ),
        Some('0'..='9' | '-') => (TagElementKind::Numeric, lex_numeric(rest, offset)),
        _ => (TagElementKind::Variable, lex_variable(rest, offset)),
    };
    let (kind, at, rest, offset) = if rest.starts_with('|')
        && matches!(kind, TagElementKind::Text | TagElementKind::TranslatedText)
    {
        let (filters_at, rest, offset) = lex_variable(rest, offset);
        let at = (at.0, at.1 + filters_at.1);
        (TagElementKind::Variable, at, rest, offset)
    } else {
        (kind, at, rest, offset)
    };
    match rest.next_whitespace() {
        0 => {
            let next = trim_start(rest);
            Ok((kind, at, next, offset + rest.len() - next.len()))
        }
        n => Err(LexerError::InvalidRemainder {
            at: (offset, n).into(),
        }),
    }
}

impl TagElementToken {
    pub fn content_at(&self) -> At {
        match self.kind {
            TagElementKind::Variable => self.at,
            TagElementKind::Numeric => self.at,
            TagElementKind::Text => text_content_at(self.at),
            TagElementKind::TranslatedText => translated_text_content_at(self.at),
        }
    }
}

pub struct TagElementLexer<'t> {
    rest: &'t str,
    offset: usize,
}

impl<'t> TagElementLexer<'t> {
    pub fn new(template: TemplateString<'t>, parts: TagParts) -> Self {
        Self {
            rest: template.content(parts.at),
            offset: parts.at.0,
        }
    }
}

impl Iterator for TagElementLexer<'_> {
    type Item = Result<TagElementToken, LexerError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        Some(match lex_tag_element(self.rest, self.offset) {
            Ok((kind, at, rest, offset)) => {
                self.rest = rest;
                self.offset = offset;
                Ok(TagElementToken { at, kind })
            }
            Err(e) => {
                self.rest = "";
                Err(e)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lex_text() {
        let template = "{% url 'foo' %}";
        let parts = TagParts { at: (7, 5) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 5),
            kind: TagElementKind::Text,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_text_with_filter() {
        let template = "{% url 'foo'|upper next %}";
        let parts = TagParts { at: (7, 16) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 11),
            kind: TagElementKind::Variable,
        };
        let next = TagElementToken {
            at: (19, 4),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name), Ok(next)]);
    }

    #[test]
    fn test_lex_translated_text_with_filter() {
        let template = "{% url _('foo')|add:_('bar') %}";
        let parts = TagParts { at: (7, 21) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 21),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_text_double_quotes() {
        let template = "{% url \"foo\" %}";
        let parts = TagParts { at: (7, 5) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 5),
            kind: TagElementKind::Text,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_text_incomplete() {
        let template = "{% url 'foo %}";
        let parts = TagParts { at: (7, 4) };
        let mut lexer = TagElementLexer::new(template.into(), parts);
        let error = lexer.next().unwrap().unwrap_err();
        assert_eq!(error, LexerError::IncompleteString { at: (7, 4).into() });
    }

    #[test]
    fn test_lex_variable() {
        let template = "{% url foo %}";
        let parts = TagParts { at: (7, 3) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 3),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_filter() {
        let template = "{% url foo|default:'home' %}";
        let parts = TagParts { at: (7, 18) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 18),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_filter_inner_double_quote() {
        let template = "{% url foo|default:'home\"' %}";
        let parts = TagParts { at: (7, 19) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 19),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_filter_inner_single_quote() {
        let template = "{% url foo|default:\"home'\" %}";
        let parts = TagParts { at: (7, 19) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 19),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_filter_inner_whitespace() {
        let template = "{% url foo|default:'home url' %}";
        let parts = TagParts { at: (7, 22) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 22),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_leading_underscore() {
        let template = "{% url _foo %}";
        let parts = TagParts { at: (7, 4) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 4),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_translated() {
        let template = "{% url _('foo') %}";
        let parts = TagParts { at: (7, 8) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 8),
            kind: TagElementKind::TranslatedText,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_translated_incomplete() {
        let template = "{% url _('foo' %}";
        let parts = TagParts { at: (7, 7) };
        let mut lexer = TagElementLexer::new(template.into(), parts);
        let error = lexer.next().unwrap().unwrap_err();
        assert_eq!(
            error,
            LexerError::IncompleteTranslatedString { at: (7, 7).into() }
        );
    }

    #[test]
    fn test_lex_numeric() {
        let template = "{% url 5 %}";
        let parts = TagParts { at: (7, 1) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let name = TagElementToken {
            at: (7, 1),
            kind: TagElementKind::Numeric,
        };
        assert_eq!(tokens, vec![Ok(name)]);
    }

    #[test]
    fn test_lex_multiple_tokens() {
        let template = "{% url 'home' next %}";
        let parts = TagParts { at: (7, 11) };
        let lexer = TagElementLexer::new(template.into(), parts);
        let tokens: Vec<_> = lexer.collect();
        let home = TagElementToken {
            at: (7, 6),
            kind: TagElementKind::Text,
        };
        let next = TagElementToken {
            at: (14, 4),
            kind: TagElementKind::Variable,
        };
        assert_eq!(tokens, vec![Ok(home), Ok(next)]);
    }

    #[test]
    fn test_lex_incomplete_kwarg() {
        let template = "{% url name= %}";
        let parts = TagParts { at: (7, 5) };
        let mut lexer = TagElementLexer::new(template.into(), parts);
        let error = lexer.next().unwrap().unwrap_err();
        assert_eq!(error, LexerError::InvalidRemainder { at: (11, 1).into() });
    }

    #[test]
    fn test_lex_incomplete_kwarg_args() {
        let template = "{% url name= foo %}";
        let parts = TagParts { at: (7, 9) };
        let mut lexer = TagElementLexer::new(template.into(), parts);
        let error = lexer.next().unwrap().unwrap_err();
        assert_eq!(error, LexerError::InvalidRemainder { at: (11, 1).into() });
    }

    #[test]
    fn test_lex_invalid_remainder() {
        let template = "{% url 'foo'remainder %}";
        let parts = TagParts { at: (7, 14) };
        let mut lexer = TagElementLexer::new(template.into(), parts);
        let error = lexer.next().unwrap().unwrap_err();
        assert_eq!(error, LexerError::InvalidRemainder { at: (12, 9).into() });
    }
}

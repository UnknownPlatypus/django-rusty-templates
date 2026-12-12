//! `lexer-race <lexer> <file-list> <repeat>`: lex every listed file `repeat` times with one lexer.
use std::hint::black_box;
use std::{env, fs, process};

// The `dtl-lexer` flavours share one API, only the kind field and enum names differ.
macro_rules! dtl {
    ($krate:ident, $field:ident, $kind:ident) => {
        |source| {
            $krate::core::Lexer::new(source.into())
                .filter(|token| token.$field != $krate::core::$kind::Text)
                .count()
        }
    };
}

/// Lexes `source` and returns how many variable, tag and comment tokens it holds.
/// Text tokens are left out because lexers split text differently.
type Lex = fn(&str) -> usize;

const LEXERS: [(&str, Lex); 6] = [
    // Reads the files and lexes nothing: the cost of startup and I/O.
    ("noop", |_| 0),
    ("local", dtl!(local, kind, TokenKind)),
    ("upstream", dtl!(upstream, kind, TokenKind)),
    ("linear", dtl!(linear, kind, TokenKind)),
    ("agentic", dtl!(agentic, token_type, TokenType)),
    ("mason", |source| {
        mason::lexer::tokenize(source, false)
            .iter()
            .filter(|token| token.kind != mason::lexer::TokenKind::Text)
            .count()
    }),
];

fn main() {
    let args: Vec<String> = env::args().collect();
    let parsed = match &args[..] {
        [_, name, list, repeat] => LEXERS
            .iter()
            .find(|(lexer, _)| lexer == name)
            .zip(repeat.parse::<u32>().ok())
            .map(|((_, lex), repeat)| (name, lex, list, repeat)),
        _ => None,
    };
    let Some((name, lex, list, repeat)) = parsed else {
        let names: Vec<_> = LEXERS.iter().map(|(name, _)| *name).collect();
        eprintln!(
            "usage: lexer-race <{}> <file-list> <repeat>",
            names.join("|")
        );
        process::exit(2);
    };
    let list = fs::read_to_string(list).expect("readable file list");
    // Files that are not UTF-8 are skipped, the same way for every lexer.
    let sources: Vec<String> = list
        .lines()
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect();

    let mut tokens = 0;
    for _ in 0..repeat {
        tokens = sources.iter().map(|source| lex(black_box(source))).sum();
    }
    let bytes: usize = sources.iter().map(String::len).sum();
    println!(
        "{name:9} {} files  {bytes} bytes  {tokens} non-text tokens",
        sources.len()
    );
}

//! Tokenizer for the XS shader subset (see `mod.rs` for the grammar).

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(f32, bool), // value, is_float
    Sym(&'static str),
    Eof,
}

#[derive(Debug, thiserror::Error)]
pub enum LexError {
    #[error("unexpected character {0:?} at byte {1}")]
    UnexpectedChar(char, usize),
    #[error("unterminated block comment at byte {0}")]
    UnterminatedComment(usize),
}

const SYMS: &[&str] = &[
    "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "++", "--", "::", "+", "-", "*",
    "/", "%", "<", ">", "=", "!", "?", ":", ";", ",", "(", ")", "{", "}", "[", "]", ".",
];

pub fn lex(src: &str) -> Result<Vec<Tok>, LexError> {
    let bytes = src.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // Comments (metadata was already extracted by mod.rs).
        if src[i..].starts_with("//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if src[i..].starts_with("/*") {
            let start = i;
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if &src[i..i + 2] == "*/" {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err(LexError::UnterminatedComment(start));
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(Tok::Ident(src[start..i].to_string()));
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()))
        {
            let start = i;
            let mut is_float = c == '.';
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'.' {
                is_float = true;
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                is_float = true;
                i += 1;
                if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text = &src[start..i];
            let value: f32 = text
                .parse()
                .map_err(|_| LexError::UnexpectedChar(c, start))?;
            toks.push(Tok::Num(value, is_float));
            continue;
        }
        let mut matched = None;
        for sym in SYMS {
            if src[i..].starts_with(sym) {
                matched = Some(*sym);
                break;
            }
        }
        match matched {
            Some(sym) => {
                toks.push(Tok::Sym(sym));
                i += sym.len();
            }
            None => return Err(LexError::UnexpectedChar(c, i)),
        }
    }
    toks.push(Tok::Eof);
    Ok(toks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_sample() {
        let toks =
            lex("float map(vec3 v){ return i_color_index * step(length(v), 1.0); } // x").unwrap();
        assert!(matches!(toks[0], Tok::Ident(ref s) if s == "float"));
        assert_eq!(*toks.last().unwrap(), Tok::Eof);
    }
}

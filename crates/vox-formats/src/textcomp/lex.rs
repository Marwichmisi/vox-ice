//! EPH lexer/parser for text components (REA report 13 §3).
//!
//! Grammar (writer subset plus documented tolerances):
//! `file := statement*`, `statement := element ((":" | "=") element)*`,
//! `element := token | "{" statement* "}"` (also `()`/`[]`/`<>` lists).
//! Whitespace `<= 0x20` skipped, `//` and `/*…*/` comments skipped
//! (`#` is an error, matching the reference lexer), identifiers may
//! continue with `[A-Za-z0-9_./\\-]`, quoted strings process the
//! reference escape table (unknown escapes truncate), numbers are
//! kept as raw token text (dec/hex/oct/bin).

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tok {
    Ident(String),
    Number(String),
    Str(String),
    Op(String),
}

impl Tok {
    pub(super) fn text(&self) -> &str {
        match self {
            Tok::Ident(s) | Tok::Number(s) | Tok::Str(s) | Tok::Op(s) => s,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Elem {
    Tok(Tok),
    List(Vec<Vec<Elem>>),
}

impl Elem {
    pub(super) fn text(&self) -> String {
        match self {
            Elem::Tok(t) => t.text().to_string(),
            Elem::List(_) => String::new(),
        }
    }
    pub(super) fn as_list(&self) -> Option<&Vec<Vec<Elem>>> {
        match self {
            Elem::List(stmts) => Some(stmts),
            Elem::Tok(_) => None,
        }
    }
}

fn unescape(raw: &[u8]) -> String {
    if !raw.contains(&b'\\') {
        return String::from_utf8_lossy(raw).into_owned();
    }
    let mut out: Vec<u8> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] != b'\\' {
            out.push(raw[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= raw.len() {
            break;
        }
        let c = raw[i];
        i += 1;
        let decoded: Option<u8> = match c {
            b'a' => Some(7),
            b'b' => Some(8),
            b'f' => Some(12),
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b't' => Some(b'\t'),
            b'v' => Some(11),
            b'\'' => Some(b'\''),
            b'"' => Some(b'"'),
            b'\\' => Some(b'\\'),
            b'?' => Some(b'?'),
            b'0' => None, // decoded NUL truncates the string
            b'x' => {
                let mut v: u32 = 0;
                let mut any = false;
                while i < raw.len() && (raw[i] as char).is_ascii_hexdigit() {
                    v = v.wrapping_mul(16) + (raw[i] as char).to_digit(16).unwrap_or(0);
                    any = true;
                    i += 1;
                }
                if any && v != 0 {
                    Some(v.min(255) as u8)
                } else {
                    None
                }
            }
            b'c' => {
                // \cOOO octal per reference unescaper.
                let mut v: u32 = 0;
                let mut any = false;
                while i < raw.len() && (b'0'..=b'7').contains(&raw[i]) {
                    v = v.wrapping_mul(8) + (raw[i] - b'0') as u32;
                    any = true;
                    i += 1;
                }
                if any && v != 0 {
                    Some(v.min(255) as u8)
                } else {
                    None
                }
            }
            b'1'..=b'9' => {
                // Decimal \DDD accumulation (default case).
                let mut v: u32 = (c - b'0') as u32;
                while i < raw.len() && raw[i].is_ascii_digit() {
                    v = v.wrapping_mul(10) + (raw[i] - b'0') as u32;
                    i += 1;
                }
                if v != 0 {
                    Some(v.min(255) as u8)
                } else {
                    None
                }
            }
            _ => None, // unknown escape decodes to 0 -> truncate
        };
        match decoded {
            Some(b) => out.push(b),
            None => break, // truncated at decoded NUL
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct Lexer<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }
    fn peek2(&self) -> Option<u8> {
        self.b.get(self.at + 1).copied()
    }

    fn skip_ws_comments(&mut self) -> Result<(), String> {
        loop {
            match self.peek() {
                Some(c) if c <= 0x20 => self.at += 1,
                Some(b'/') if self.peek2() == Some(b'/') => {
                    while let Some(c) = self.peek() {
                        if c == b'\n' {
                            break;
                        }
                        self.at += 1;
                    }
                }
                Some(b'/') if self.peek2() == Some(b'*') => {
                    self.at += 2;
                    let mut closed = false;
                    while self.at + 1 < self.b.len() {
                        if self.b[self.at] == b'*' && self.b[self.at + 1] == b'/' {
                            self.at += 2;
                            closed = true;
                            break;
                        }
                        self.at += 1;
                    }
                    if !closed {
                        return Err("unterminated block comment".into());
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn quoted(&mut self, quote: u8) -> Result<String, String> {
        self.at += 1; // opening quote
        let start = self.at;
        while let Some(c) = self.peek() {
            if c == b'\\' {
                self.at += 2; // escape skipper keeps \' inside the token
                continue;
            }
            if c == quote {
                let raw = &self.b[start..self.at];
                self.at += 1;
                return Ok(unescape(raw));
            }
            self.at += 1;
        }
        Err("unterminated quoted string".into())
    }

    fn block_string(&mut self) -> Result<String, String> {
        // At "[---["; content runs to "]---]".
        self.at += 5;
        let start = self.at;
        let needle = b"]---]";
        while self.at + needle.len() <= self.b.len() {
            if &self.b[self.at..self.at + needle.len()] == needle {
                let raw = &self.b[start..self.at];
                self.at += needle.len();
                return Ok(String::from_utf8_lossy(raw).into_owned());
            }
            self.at += 1;
        }
        Err("unterminated block string".into())
    }

    fn next_token(&mut self) -> Result<Option<Tok>, String> {
        self.skip_ws_comments()?;
        let Some(c) = self.peek() else {
            return Ok(None);
        };
        // Block string [---[ ... ]---]
        if self.b[self.at..].starts_with(b"[---[") {
            return Ok(Some(Tok::Str(self.block_string()?)));
        }
        match c {
            b'\'' => Ok(Some(Tok::Str(self.quoted(b'\'')?))),
            b'"' => Ok(Some(Tok::Str(self.quoted(b'"')?))),
            b'#' => Err("undefined punctuation '#'".into()),
            b'0'..=b'9' => {
                let start = self.at;
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || c == b'.' || c == b'_' {
                        self.at += 1;
                    } else {
                        break;
                    }
                }
                Ok(Some(Tok::Number(
                    String::from_utf8_lossy(&self.b[start..self.at]).into_owned(),
                )))
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = self.at;
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'/' | b'\\' | b'-') {
                        // Stop before a // comment opener.
                        if c == b'/' && self.peek2() == Some(b'/') {
                            break;
                        }
                        self.at += 1;
                    } else {
                        break;
                    }
                }
                Ok(Some(Tok::Ident(
                    String::from_utf8_lossy(&self.b[start..self.at]).into_owned(),
                )))
            }
            _ => {
                const OPS2: [&str; 6] = ["::", "->", ">=", "<=", "==", "++"];
                let two = self.b.get(self.at..self.at + 2).unwrap_or(&[]);
                if two.len() == 2 {
                    if let Ok(s) = std::str::from_utf8(two) {
                        if OPS2.contains(&s) {
                            self.at += 2;
                            return Ok(Some(Tok::Op(s.to_string())));
                        }
                    }
                }
                if matches!(
                    c,
                    b':' | b'=' | b'{' | b'}' | b'(' | b')' | b'[' | b']' | b'<' | b'>'
                ) {
                    self.at += 1;
                    return Ok(Some(Tok::Op((c as char).to_string())));
                }
                Err(format!("unexpected character {:?}", c as char))
            }
        }
    }
}

/// Parse a whole component file into top-level statements
/// (each statement is a chain of elements). An embedded NUL
/// truncates the input, as in the reference (C-string buffer)..
///
pub(super) fn parse_statements(text: &str) -> Result<Vec<Vec<Elem>>, String> {
    let bytes = text.as_bytes();
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut lx = Lexer {
        b: &bytes[..end],
        at: 0,
    };
    let mut toks = Vec::new();
    while let Some(t) = lx.next_token()? {
        toks.push(t);
    }
    let mut pos = 0usize;
    parse_stmt_list(&toks, &mut pos, None)
}

fn parse_stmt_list(
    toks: &[Tok],
    pos: &mut usize,
    terminator: Option<&str>,
) -> Result<Vec<Vec<Elem>>, String> {
    let mut out = Vec::new();
    loop {
        match toks.get(*pos) {
            None => {
                if let Some(t) = terminator {
                    return Err(format!("expect {t}"));
                }
                return Ok(out);
            }
            Some(Tok::Op(o)) if Some(o.as_str()) == terminator => {
                *pos += 1;
                return Ok(out);
            }
            _ => {}
        }
        out.push(parse_statement(toks, pos)?);
    }
}

fn parse_statement(toks: &[Tok], pos: &mut usize) -> Result<Vec<Elem>, String> {
    let mut chain = vec![parse_element(toks, pos)?];
    while let Some(Tok::Op(o)) = toks.get(*pos) {
        if o == ":" || o == "=" {
            *pos += 1;
            chain.push(parse_element(toks, pos)?);
        } else {
            break;
        }
    }
    Ok(chain)
}

fn parse_element(toks: &[Tok], pos: &mut usize) -> Result<Elem, String> {
    let Some(tok) = toks.get(*pos) else {
        return Err("unexpected end of input".into());
    };
    let close = match tok {
        Tok::Op(o) if o == "{" => Some("}"),
        Tok::Op(o) if o == "(" => Some(")"),
        Tok::Op(o) if o == "[" => Some("]"),
        Tok::Op(o) if o == "<" => Some(">"),
        _ => None,
    };
    if let Some(close) = close {
        *pos += 1;
        let inner = parse_stmt_list(toks, pos, Some(close))?;
        return Ok(Elem::List(inner));
    }
    if matches!(tok, Tok::Op(_)) {
        return Err(format!("unexpected operator {}", tok.text()));
    }
    *pos += 1;
    Ok(Elem::Tok(tok.clone()))
}

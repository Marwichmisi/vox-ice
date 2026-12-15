//! Recursive-descent / Pratt parser for the XS subset.

use super::ast::*;
use super::lexer::{lex, LexError, Tok};

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error(transparent)]
    Lex(#[from] LexError),
    #[error("parse error at token {token}: {msg}")]
    At { token: usize, msg: String },
}

const TYPES: &[&str] = &["float", "int", "vec2", "vec3", "vec4", "bool", "void"];

pub fn parse(src: &str) -> Result<Program, ParseError> {
    let toks = lex(src)?;
    let mut p = Parser { toks, at: 0 };
    let mut prog = Program::default();
    while !p.at_eof() {
        prog.functions.push(p.function()?);
    }
    Ok(prog)
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn err(&self, msg: &str) -> ParseError {
        ParseError::At {
            token: self.at,
            msg: msg.to_string(),
        }
    }
    fn peek(&self) -> &Tok {
        &self.toks[self.at]
    }
    fn at_eof(&self) -> bool {
        matches!(self.peek(), Tok::Eof)
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.at].clone();
        if self.at + 1 < self.toks.len() {
            self.at += 1;
        }
        t
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        if matches!(self.peek(), Tok::Sym(x) if *x == s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn expect_sym(&mut self, s: &str) -> Result<(), ParseError> {
        if self.eat_sym(s) {
            Ok(())
        } else {
            Err(self.err(&format!("expected '{s}'")))
        }
    }
    fn ident(&mut self) -> Result<String, ParseError> {
        match self.bump() {
            Tok::Ident(s) => Ok(s),
            _ => Err(self.err("expected identifier")),
        }
    }
    fn peek_ident(&self) -> Option<&str> {
        match self.peek() {
            Tok::Ident(s) => Some(s),
            _ => None,
        }
    }
    fn is_type(&self) -> bool {
        self.peek_ident().is_some_and(|s| TYPES.contains(&s))
    }

    fn function(&mut self) -> Result<Function, ParseError> {
        let _is_const = self.eat_ident("const");
        let ret_ty = self.ident()?;
        let name = self.ident()?;
        self.expect_sym("(")?;
        let mut params = Vec::new();
        if !matches!(self.peek(), Tok::Sym(")")) {
            loop {
                let ty = self.ident()?;
                let pname = self.ident()?;
                params.push((ty, pname));
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        self.expect_sym(")")?;
        self.expect_sym("{")?;
        let body = self.block()?;
        Ok(Function {
            name,
            ret_ty,
            params,
            body,
        })
    }

    fn eat_ident(&mut self, s: &str) -> bool {
        if self.peek_ident() == Some(s) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut out = Vec::new();
        while !matches!(self.peek(), Tok::Sym("}") | Tok::Eof) {
            out.push(self.stmt()?);
        }
        self.expect_sym("}")?;
        Ok(out)
    }

    fn stmt(&mut self) -> Result<Stmt, ParseError> {
        if self.eat_ident("if") {
            self.expect_sym("(")?;
            let cond = self.expr()?;
            self.expect_sym(")")?;
            let then = if self.eat_sym("{") {
                self.block()?
            } else {
                vec![self.stmt()?]
            };
            let otherwise = if self.eat_ident("else") {
                if self.eat_sym("{") {
                    self.block()?
                } else {
                    vec![self.stmt()?]
                }
            } else {
                Vec::new()
            };
            return Ok(Stmt::If {
                cond,
                then,
                otherwise,
            });
        }
        if self.eat_ident("for") {
            self.expect_sym("(")?;
            let init = if matches!(self.peek(), Tok::Sym(";")) {
                None
            } else {
                Some(Box::new(self.decl_or_expr_stmt(true)?))
            };
            self.expect_sym(";")?;
            let cond = if matches!(self.peek(), Tok::Sym(";")) {
                None
            } else {
                Some(self.expr()?)
            };
            self.expect_sym(";")?;
            let step = if matches!(self.peek(), Tok::Sym(")")) {
                None
            } else {
                Some(Box::new(self.decl_or_expr_stmt(true)?))
            };
            self.expect_sym(")")?;
            let body = if self.eat_sym("{") {
                self.block()?
            } else {
                vec![self.stmt()?]
            };
            return Ok(Stmt::For {
                init,
                cond,
                step,
                body,
            });
        }
        if self.eat_ident("return") {
            let e = self.expr()?;
            self.expect_sym(";")?;
            return Ok(Stmt::Return(e));
        }
        if matches!(self.peek(), Tok::Sym("{")) {
            self.bump();
            return Ok(Stmt::Block(self.block()?));
        }
        self.decl_or_expr_stmt(false)
    }

    /// Declaration or expression/assignment statement.
    /// `in_for` = semicolon already handled by caller for init/step.
    fn decl_or_expr_stmt(&mut self, in_for: bool) -> Result<Stmt, ParseError> {
        let is_const = self.peek_ident() == Some("const");
        let save = self.at;
        if is_const {
            self.bump();
        }
        if self.is_type() && self.peek2_is_ident() {
            let ty = self.ident()?;
            let name = self.ident()?;
            let init = if self.eat_sym("=") {
                Some(self.expr()?)
            } else {
                None
            };
            if !in_for {
                self.expect_sym(";")?;
            }
            return Ok(Stmt::Decl {
                ty,
                name,
                init,
                is_const,
            });
        }
        self.at = save;
        // Assignment?
        let target = self.expr()?;
        for op in ["=", "+=", "-=", "*=", "/="] {
            if matches!(self.peek(), Tok::Sym(s) if *s == op) {
                self.bump();
                let value = self.expr()?;
                if !in_for {
                    self.expect_sym(";")?;
                }
                let boxed: &'static str = match op {
                    "=" => "=",
                    "+=" => "+=",
                    "-=" => "-=",
                    "*=" => "*=",
                    _ => "/=",
                };
                return Ok(Stmt::Assign {
                    target,
                    op: boxed,
                    value,
                });
            }
        }
        // Postfix ++ / -- as a statement (for-loop step).
        if let Tok::Sym(s) = self.peek().clone() {
            if s == "++" || s == "--" {
                self.bump();
                let delta = if s == "++" {
                    Expr::Num(1.0, false)
                } else {
                    Expr::Num(-1.0, false)
                };
                let value = Expr::Binary(BinOp::Add, Box::new(target.clone()), Box::new(delta));
                return Ok(Stmt::Assign {
                    target,
                    op: "=",
                    value,
                });
            }
        }
        if !in_for {
            self.expect_sym(";")?;
        }
        Ok(Stmt::ExprStmt(target))
    }

    fn peek2_is_ident(&self) -> bool {
        matches!(self.toks.get(self.at + 1), Some(Tok::Ident(_)))
    }

    // --- expressions (precedence climbing) ---

    fn expr(&mut self) -> Result<Expr, ParseError> {
        self.ternary()
    }

    fn ternary(&mut self) -> Result<Expr, ParseError> {
        let cond = self.binary(1)?;
        if self.eat_sym("?") {
            let a = self.expr()?;
            self.expect_sym(":")?;
            let b = self.ternary()?;
            return Ok(Expr::Ternary(Box::new(cond), Box::new(a), Box::new(b)));
        }
        Ok(cond)
    }

    fn binary(&mut self, min_prec: u8) -> Result<Expr, ParseError> {
        let mut lhs = self.unary()?;
        loop {
            let (op, prec) = match self.peek() {
                Tok::Sym("||") => (BinOp::Or, 1),
                Tok::Sym("&&") => (BinOp::And, 2),
                Tok::Sym("==") => (BinOp::Eq, 3),
                Tok::Sym("!=") => (BinOp::Ne, 3),
                Tok::Sym("<") => (BinOp::Lt, 4),
                Tok::Sym("<=") => (BinOp::Le, 4),
                Tok::Sym(">") => (BinOp::Gt, 4),
                Tok::Sym(">=") => (BinOp::Ge, 4),
                Tok::Sym("+") => (BinOp::Add, 5),
                Tok::Sym("-") => (BinOp::Sub, 5),
                Tok::Sym("*") => (BinOp::Mul, 6),
                Tok::Sym("/") => (BinOp::Div, 6),
                Tok::Sym("%") => (BinOp::Mod, 6),
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.bump();
            let rhs = self.binary(prec + 1)?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat_sym("-") {
            return Ok(Expr::Unary(UnOp::Neg, Box::new(self.unary()?)));
        }
        if self.eat_sym("!") {
            return Ok(Expr::Unary(UnOp::Not, Box::new(self.unary()?)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, ParseError> {
        let mut e = self.primary()?;
        loop {
            if self.eat_sym(".") {
                let field = self.ident()?;
                e = Expr::Swizzle(Box::new(e), field);
                continue;
            }
            if self.eat_sym("[") {
                let idx = self.expr()?;
                self.expect_sym("]")?;
                e = Expr::Index(Box::new(e), Box::new(idx));
                continue;
            }
            break;
        }
        Ok(e)
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        match self.bump() {
            Tok::Num(v, is_float) => Ok(Expr::Num(v, is_float)),
            Tok::Ident(name) => {
                if self.eat_sym("(") {
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Tok::Sym(")")) {
                        loop {
                            args.push(self.expr()?);
                            if !self.eat_sym(",") {
                                break;
                            }
                        }
                    }
                    self.expect_sym(")")?;
                    Ok(Expr::Call(name, args))
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Tok::Sym("(") => {
                let e = self.expr()?;
                self.expect_sym(")")?;
                Ok(e)
            }
            _ => Err(self.err("expected expression")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample_functions() {
        let src = "float map(vec3 v){ const float PI = 3.1415926; v = (v - i_volume_size * 0.5) / (i_volume_size * 0.5); return i_color_index * step(length(v), 1.0); }";
        let prog = parse(src).unwrap();
        assert_eq!(prog.functions.len(), 1);
        assert_eq!(prog.functions[0].name, "map");
    }
}

//! AST for the XS subset actually used by the shipped sample shaders.

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f32, bool),
    Var(String),
    Call(String, Vec<Expr>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Swizzle(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Decl {
        ty: String,
        name: String,
        init: Option<Expr>,
        is_const: bool,
    },
    Assign {
        target: Expr,
        op: &'static str,
        value: Expr,
    },
    ExprStmt(Expr),
    Return(Expr),
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        step: Option<Box<Stmt>>,
        body: Vec<Stmt>,
    },
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub ret_ty: String,
    pub params: Vec<(String, String)>, // (type, name)
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub functions: Vec<Function>,
}

impl Program {
    pub fn find(&self, name: &str) -> Option<&Function> {
        self.functions.iter().find(|f| f.name == name)
    }
}

/// One `// arg : { ... }` metadata entry from the xs_begin/xs_end block.
#[derive(Clone, Debug, PartialEq)]
pub struct ArgMeta {
    pub var: String,
    pub name: String,
    pub default: f32,
    pub range: (f32, f32),
}

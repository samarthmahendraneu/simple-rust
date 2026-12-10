use simplerust_diagnostics::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub raw: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub doc_comments: Vec<String>,
    pub comments: Vec<String>,
    pub attributes: Vec<Attribute>,
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Import(ImportDecl),
    Module(ModuleDecl),
    Const(ConstDecl),
    Static(StaticDecl),
    ExternBlock(ExternBlockDecl),
    MacroDef(MacroDefDecl),
    MacroCall {
        path: Vec<String>,
        delim: char,
        body: String,
    },
    RawRust(String),
    Function(FunctionDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplDecl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroDefDecl {
    pub name: String,
    pub body: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleDecl {
    pub is_public: bool,
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    pub is_public: bool,
    pub name: String,
    pub ty: Type,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StaticDecl {
    pub is_public: bool,
    pub is_mutable: bool,
    pub name: String,
    pub ty: Type,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternFnSig {
    pub doc_comments: Vec<String>,
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<Type>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternBlockDecl {
    pub abi: String,
    pub functions: Vec<ExternFnSig>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDecl {
    pub path: Vec<String>,
    pub alias: Option<String>,
    pub items: Vec<ImportItem>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportItem {
    pub name: String,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenericParam {
    pub kind: GenericParamKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GenericParamKind {
    Lifetime(String),
    Type { name: String, bounds: Vec<Type> },
    Const { name: String, ty: Type },
}

#[derive(Debug, Clone, PartialEq)]
pub struct WherePredicate {
    pub ty: Type,
    pub bounds: Vec<Type>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub is_public: bool,
    pub is_async: bool,
    pub abi: Option<String>,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub return_type: Option<Type>,
    pub where_clause: Vec<WherePredicate>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    SelfParam {
        lifetime: Option<String>,
        is_borrow: bool,
        is_mutable: bool,
        span: Span,
    },
    Typed {
        is_mutable: bool,
        name: String,
        ty: Type,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    pub is_public: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub where_clause: Vec<WherePredicate>,
    pub is_tuple: bool,
    pub fields: Vec<StructField>,
    pub tuple_fields: Vec<TupleField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructField {
    pub doc_comments: Vec<String>,
    pub is_public: bool,
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TupleField {
    pub doc_comments: Vec<String>,
    pub is_public: bool,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    pub is_public: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub where_clause: Vec<WherePredicate>,
    pub variants: Vec<EnumVariant>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumVariant {
    pub doc_comments: Vec<String>,
    pub name: String,
    pub kind: EnumVariantKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EnumVariantKind {
    Unit,
    Tuple(Vec<Type>),
    Struct(Vec<StructField>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraitDecl {
    pub is_public: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub where_clause: Vec<WherePredicate>,
    pub assoc_types: Vec<AssocTypeDecl>,
    pub methods: Vec<TraitMethod>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssocTypeDecl {
    pub name: String,
    pub bounds: Vec<Type>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraitMethod {
    pub doc_comments: Vec<String>,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub return_type: Option<Type>,
    pub where_clause: Vec<WherePredicate>,
    pub body: Option<Vec<Stmt>>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImplDecl {
    pub generics: Vec<GenericParam>,
    pub target: Type,
    pub trait_ty: Option<Type>,
    pub where_clause: Vec<WherePredicate>,
    pub assoc_types: Vec<(String, Type, Span)>,
    pub methods: Vec<Item>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    Named {
        path: Vec<String>,
        args: Vec<Type>,
        assoc_args: Vec<(String, Type)>,
    },
    Lifetime(String),
    FnTrait {
        name: String,
        params: Vec<Type>,
        ret: Option<Box<Type>>,
    },
    Borrow {
        lifetime: Option<String>,
        is_mutable: bool,
        inner: Box<Type>,
    },
    Dynamic(Box<Type>),
    Tuple(Vec<Type>),
    Slice(Box<Type>),
    Array {
        elem: Box<Type>,
        len: Box<Expr>,
    },
    ConstExpr(Box<Expr>),
    Unit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    Ident {
        is_mutable: bool,
        name: String,
    },
    Tuple(Vec<Pattern>),
    Or(Vec<Pattern>),
    Wildcard,
    Literal(Expr),
    Variant {
        path: Vec<String>,
        args: Vec<Pattern>,
    },
    Struct {
        path: Vec<String>,
        fields: Vec<(String, Option<Pattern>)>,
        has_rest: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Let {
        is_mutable: bool,
        pattern: Pattern,
        ty: Option<Type>,
        value: Expr,
    },
    LetElse {
        pattern: Pattern,
        ty: Option<Type>,
        value: Expr,
        else_body: Vec<Stmt>,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },
    Return(Option<Expr>),
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_branch: Option<Vec<Stmt>>,
    },
    IfLet {
        pattern: Pattern,
        expr: Expr,
        body: Vec<Stmt>,
        else_branch: Option<Vec<Stmt>>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    WhileLet {
        pattern: Pattern,
        expr: Expr,
        body: Vec<Stmt>,
    },
    Loop {
        body: Vec<Stmt>,
    },
    For {
        pattern: Pattern,
        iter: Expr,
        body: Vec<Stmt>,
    },
    Match {
        expr: Expr,
        arms: Vec<MatchArm>,
    },
    Unsafe {
        body: Vec<Stmt>,
    },
    RawRust(String),
    Comment(String),
    Break,
    Continue,
    Pass,
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    IntLit(String),
    FloatLit(String),
    StringLit(String),
    CharLit(String),
    BoolLit(bool),
    Ident(String),
    Path(Vec<String>),
    Borrow {
        is_mutable: bool,
        expr: Box<Expr>,
    },
    Try(Box<Expr>),
    Await(Box<Expr>),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    Call {
        callee: Box<Expr>,
        type_args: Vec<Type>,
        args: Vec<Expr>,
    },
    MacroCall {
        path: Vec<String>,
        delim: char,
        body: String,
    },
    FieldAccess {
        base: Box<Expr>,
        field: String,
    },
    TupleIndex {
        base: Box<Expr>,
        index: String,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Tuple(Vec<Expr>),
    Array(Vec<Expr>),
    ArrayRepeat {
        value: Box<Expr>,
        len: Box<Expr>,
    },
    StructInit {
        path: Vec<String>,
        fields: Vec<(String, Expr)>,
    },
    Closure {
        is_move: bool,
        params: Vec<ClosureParam>,
        body: Box<Expr>,
    },
    Group(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClosureParam {
    pub is_mutable: bool,
    pub name: String,
    pub ty: Option<Type>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    Deref,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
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

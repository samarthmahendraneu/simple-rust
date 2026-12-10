# SimpleRust Grammar (EBNF, v1.0.0)

This document defines the exact grammar accepted by `simplerust-parser` in v1.0.0 (frozen under [docs/STABILITY.md](docs/STABILITY.md)).

```ebnf
Program         ::= ((DocComment | Comment | Attribute)* Item | NEWLINE)* EOF ;
Attribute       ::= "@" IDENT (("." | "::") IDENT)* ("(" ... ")")? ;

Item            ::= ImportStmt
                  | ModuleDecl
                  | ConstDecl
                  | StaticDecl
                  | ExternBlockDecl
                  | MacroDefDecl
                  | ItemMacroCall
                  | RawRustBlock
                  | FunctionDecl
                  | StructDecl
                  | EnumDecl
                  | TraitDecl
                  | ImplDecl ;

ModuleDecl      ::= "public"? "module" IDENT NEWLINE ;
ImportStmt      ::= "import" ModulePath ( "as" IDENT | ":" ImportItem ("," ImportItem)* )? NEWLINE ;
ImportItem      ::= IDENT ("as" IDENT)? ;
ModulePath      ::= IDENT (("." | "::") IDENT)* ;
ConstDecl       ::= "public"? "const" IDENT ":" Type "=" Expr NEWLINE ;
StaticDecl      ::= "public"? "static" "mutable"? IDENT ":" Type "=" Expr NEWLINE ;
ExternBlockDecl ::= "extern" STRING? ":" NEWLINE INDENT (DocComment | Comment | ExternFnSig | NEWLINE)+ DEDENT ;
ExternFnSig     ::= "public"? "function" IDENT GenericParams? "(" ParamList? ")" ("->" Type)? NEWLINE ;
MacroDefDecl    ::= "macro" IDENT ":" NEWLINE INDENT <verbatim macro_rules! arms> DEDENT ;
ItemMacroCall   ::= Path MacroArgs NEWLINE ;
RawRustBlock    ::= "rust" ":" NEWLINE INDENT <verbatim Rust lines> DEDENT ;
WhereClause     ::= "where" WherePredicate ("," WherePredicate)* ","? ;
WherePredicate  ::= Lifetime ("+" Lifetime)* | Type ":" Type ("+" Type)* ;

GenericParams   ::= "[" GenericParam ("," GenericParam)* ","? "]" ;
GenericParam    ::= "lifetime" IDENT
                  | "const" IDENT ":" Type
                  | IDENT (":" Type ("+" Type)*)? ;

FunctionDecl    ::= "public"? ("extern" STRING?)? "async"? "function" IDENT GenericParams? "(" ParamList? ")" ("->" Type)? WhereClause? ":" Block ;
ParamList       ::= Param ("," Param)* ","? ;
Param           ::= "borrow" ("lifetime" IDENT)? "mutable"? "self"
                  | "mutable"? "self"
                  | "mutable"? IDENT ":" Type ;

StructDecl      ::= "public"? "struct" IDENT GenericParams? WhereClause? ( "(" TupleField ("," TupleField)* ","? ")" NEWLINE | ":" NEWLINE INDENT StructField+ DEDENT ) ;
TupleField      ::= "public"? Type ;
StructField     ::= DocComment* Comment* "public"? IDENT ":" Type NEWLINE ;

EnumDecl        ::= "public"? "enum" IDENT GenericParams? WhereClause? ":" NEWLINE INDENT EnumVariant+ DEDENT ;
EnumVariant     ::= DocComment* IDENT ( "(" TypeList ")" | ":" NEWLINE INDENT StructField+ DEDENT )? NEWLINE ;

TraitDecl       ::= "public"? "trait" IDENT GenericParams? WhereClause? ":" NEWLINE INDENT (AssocTypeDecl | TraitMethod | "pass" | NEWLINE)+ DEDENT ;
AssocTypeDecl   ::= "type" IDENT (":" Type ("+" Type)*)? NEWLINE ;
TraitMethod     ::= DocComment* "function" IDENT GenericParams? "(" ParamList? ")" ("->" Type)? WhereClause? (":" Block | NEWLINE) ;
ImplDecl        ::= "implement" GenericParams? Type ("for" Type)? WhereClause? ":" NEWLINE INDENT ((DocComment | Comment | Attribute)* ("type" IDENT "=" Type NEWLINE | FunctionDecl) | NEWLINE)+ DEDENT ;

Block           ::= NEWLINE INDENT (Statement | Comment | RawRustBlock)+ DEDENT ;

Statement       ::= LetStmt
                  | LetElseStmt
                  | ReturnStmt
                  | IfLetStmt
                  | IfStmt
                  | WhileLetStmt
                  | WhileStmt
                  | LoopStmt
                  | ForStmt
                  | MatchStmt
                  | "unsafe" ":" Block
                  | "break" NEWLINE
                  | "continue" NEWLINE
                  | "pass" NEWLINE
                  | AssignOrExprStmt ;

LetStmt         ::= "let" "mutable"? PatternOrTuple (":" Type)? "=" Expr NEWLINE ;
LetElseStmt     ::= "let" Pattern "=" Expr "else" ":" Block ;
ReturnStmt      ::= "return" Expr? NEWLINE ;
IfLetStmt       ::= "if" "let" Pattern "=" Expr ":" Block ("else" ":" Block)? ;
IfStmt          ::= "if" Expr ":" Block ("elif" Expr ":" Block)* ("else" ":" Block)? ;
WhileLetStmt    ::= "while" "let" Pattern "=" Expr ":" Block ;
WhileStmt       ::= "while" Expr ":" Block ;
LoopStmt        ::= "loop" ":" Block ;
ForStmt         ::= "for" PatternOrTuple "in" Expr ":" Block ;
MatchStmt       ::= "match" Expr ":" NEWLINE INDENT MatchArm+ DEDENT ;
MatchArm        ::= "case" Pattern ("if" Expr)? ":" Block ;
AssignOrExprStmt::= Expr ( ("=" | "+=" | "-=" | "*=" | "/=") Expr )? NEWLINE ;

Type            ::= INT | "true" | "false"
                  | "lifetime" IDENT
                  | "dynamic" Type
                  | "borrow" ("lifetime" IDENT)? "mutable"? Type
                  | "(" (Type ("," Type)* ","?)? ")"
                  | "[" Type (";" Expr)? "]"
                  | ("Fn" | "FnMut" | "FnOnce") "(" TypeList? ")" ("->" Type)?
                  | Path ("[" TypeArg ("," TypeArg)* ","? "]")? ;
TypeArg         ::= (IDENT "=")? Type ;
TypeList        ::= Type ("," Type)* ","? ;
Path            ::= IDENT ( ("." | "::") IDENT )* ;

PatternOrTuple  ::= Pattern ("," Pattern)* ","? ;
Pattern         ::= PatternAtom ("|" PatternAtom)* ;
PatternAtom     ::= "_"
                  | "mutable" IDENT
                  | IDENT ( PathSuffix? "(" PatternList? ")" | PathSuffix? "{" StructPatternFields? "}" | PathSuffix )?
                  | "(" PatternList? ")"
                  | "-"? (INT | FLOAT)
                  | STRING | CHAR | "true" | "false" ;
StructPatternFields ::= (IDENT (":" Pattern)? ("," IDENT (":" Pattern)?)* ","? ("..")? | "..") ;
PathSuffix      ::= (("." | "::") IDENT)+ ;
PatternList     ::= Pattern ("," Pattern)* ","? ;

Expr            ::= OrExpr ;
OrExpr          ::= AndExpr ("or" AndExpr)* ;
AndExpr         ::= CmpExpr ("and" CmpExpr)* ;
CmpExpr         ::= RangeExpr ( ("==" | "!=" | "<" | "<=" | ">" | ">=") RangeExpr )* ;
RangeExpr       ::= AddExpr ( (".." | "..=") AddExpr )* ;
AddExpr         ::= MulExpr ( ("+" | "-") MulExpr )* ;
MulExpr         ::= UnaryExpr ( ("*" | "/" | "%") UnaryExpr )* ;
UnaryExpr       ::= ("-" | "not" | "*" | "borrow" "mutable"? | "try" | "await") UnaryExpr | PostfixExpr ;
PostfixExpr     ::= PrimaryExpr ( CallSuffix | GenericCallSuffix | MacroArgs | "." (IDENT | INT) | "[" Expr "]" | "?" )* ;
MacroArgs       ::= "!" ("(" ... ")" | "[" ... "]" | "{" ... "}") ;
CallSuffix      ::= "(" ArgList? ")" ;
GenericCallSuffix ::= "[" TypeList "]" "(" ArgList? ")" ;
ArgList         ::= Expr ("," Expr)* ","? ;

PrimaryExpr     ::= INT | FLOAT | STRING | CHAR | "true" | "false"
                  | "move"? "lambda" "(" ClosureParams? ")" "=>" Expr
                  | "(" (Expr ("," Expr)* ","?)? ")"
                  | "[" (Expr ";" Expr | ArgList?) "]"
                  | StructLit
                  | ColonPath ;
ClosureParams   ::= ClosureParam ("," ClosureParam)* ","? ;
ClosureParam    ::= "mutable"? IDENT (":" Type)? ;
ColonPath       ::= IDENT ("::" IDENT)* ;
StructLit       ::= (((IDENT "::")* UpperIdent) | ColonPath "." UpperIdent) "{" (IDENT ":" Expr ("," IDENT ":" Expr)* ","?)? "}" ;
(* Note: UpperIdent is an IDENT starting with an ASCII uppercase letter.
   Chained tuple indexing such as `pair.1.0` lexes `1.0` as FLOAT and is split
   into nested TupleIndex nodes by the parser. *)
```

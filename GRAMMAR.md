# SimpleRust Grammar (EBNF, v0.3.0)

This document defines the exact grammar accepted by `simplerust-parser` in v0.3.0.

```ebnf
Program         ::= ((DocComment | Attribute)* Item | NEWLINE)* EOF ;
Attribute       ::= "@" IDENT (("." | "::") IDENT)* ("(" ... ")")? ;

Item            ::= ImportStmt
                  | ModuleDecl
                  | FunctionDecl
                  | StructDecl
                  | EnumDecl
                  | TraitDecl
                  | ImplDecl ;

ModuleDecl      ::= "public"? "module" IDENT NEWLINE ;
ImportStmt      ::= "import" ModulePath ( "as" IDENT | ":" ImportItem ("," ImportItem)* )? NEWLINE ;
ImportItem      ::= IDENT ("as" IDENT)? ;
ModulePath      ::= IDENT (("." | "::") IDENT)* ;

GenericParams   ::= "[" GenericParam ("," GenericParam)* ","? "]" ;
GenericParam    ::= "lifetime" IDENT
                  | "const" IDENT ":" Type
                  | IDENT (":" Type ("+" Type)*)? ;

FunctionDecl    ::= "public"? ("extern" STRING?)? "async"? "function" IDENT GenericParams? "(" ParamList? ")" ("->" Type)? ":" Block ;
ParamList       ::= Param ("," Param)* ","? ;
Param           ::= "borrow" "mutable"? "self"
                  | "mutable"? "self"
                  | "mutable"? IDENT ":" Type ;

StructDecl      ::= "public"? "struct" IDENT GenericParams? ":" NEWLINE INDENT StructField+ DEDENT ;
StructField     ::= DocComment* "public"? IDENT ":" Type NEWLINE ;

EnumDecl        ::= "public"? "enum" IDENT GenericParams? ":" NEWLINE INDENT EnumVariant+ DEDENT ;
EnumVariant     ::= DocComment* IDENT ( "(" TypeList ")" | ":" NEWLINE INDENT StructField+ DEDENT )? NEWLINE ;

TraitDecl       ::= "public"? "trait" IDENT GenericParams? ":" NEWLINE INDENT (AssocTypeDecl | TraitMethod | "pass" | NEWLINE)+ DEDENT ;
AssocTypeDecl   ::= "type" IDENT (":" Type ("+" Type)*)? NEWLINE ;
TraitMethod     ::= DocComment* "function" IDENT GenericParams? "(" ParamList? ")" ("->" Type)? (":" Block | NEWLINE) ;
ImplDecl        ::= "implement" GenericParams? Type ("for" Type)? ":" NEWLINE INDENT ((DocComment | Attribute)* ("type" IDENT "=" Type NEWLINE | FunctionDecl) | NEWLINE)+ DEDENT ;

Block           ::= NEWLINE INDENT Statement+ DEDENT ;

Statement       ::= LetStmt
                  | ReturnStmt
                  | IfStmt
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
ReturnStmt      ::= "return" Expr? NEWLINE ;
IfStmt          ::= "if" Expr ":" Block ("elif" Expr ":" Block)* ("else" ":" Block)? ;
WhileStmt       ::= "while" Expr ":" Block ;
LoopStmt        ::= "loop" ":" Block ;
ForStmt         ::= "for" PatternOrTuple "in" Expr ":" Block ;
MatchStmt       ::= "match" Expr ":" NEWLINE INDENT MatchArm+ DEDENT ;
MatchArm        ::= "case" Pattern ("if" Expr)? ":" Block ;
AssignOrExprStmt::= Expr ( ("=" | "+=" | "-=" | "*=" | "/=") Expr )? NEWLINE ;

Type            ::= INT | "true" | "false"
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
Pattern         ::= "_"
                  | "mutable" IDENT
                  | IDENT ( PathSuffix? "(" PatternList? ")" | PathSuffix )?
                  | "(" PatternList? ")"
                  | "-"? (INT | FLOAT)
                  | STRING | CHAR | "true" | "false" ;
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
PostfixExpr     ::= PrimaryExpr ( CallSuffix | GenericCallSuffix | "." (IDENT | INT) | "[" Expr "]" | "?" )* ;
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

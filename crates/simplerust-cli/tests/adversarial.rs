use simplerust_cli::compile_source;

#[test]
fn deep_nesting_and_indentation_do_not_panic() {
    // 500 nested parentheses
    let mut parens = String::from("function main():\n    let x = ");
    parens.push_str(&"(".repeat(500));
    parens.push('1');
    parens.push_str(&")".repeat(500));
    parens.push('\n');
    let _ = compile_source("deep_parens.sr", &parens);

    // 200 levels of indentation
    let mut deep_indent = String::from("function main():\n");
    for level in 1..=200 {
        deep_indent.push_str(&"    ".repeat(level));
        deep_indent.push_str("if true:\n");
    }
    deep_indent.push_str(&"    ".repeat(201));
    deep_indent.push_str("pass\n");
    assert!(compile_source("deep_indent.sr", &deep_indent).is_err());
}

#[test]
fn nul_bytes_and_unusual_utf8_do_not_panic() {
    let bad_samples = [
        "\0\0\0",
        "function f():\n    let x = \"\\x\"",
        "\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"",
        "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[",
        "::::::::::::::::::::::::::::::",
    ];
    for (i, sample) in bad_samples.iter().enumerate() {
        assert!(compile_source(&format!("bad_sample_{i}.sr"), sample).is_err());
    }
    let valid_utf8 = "function main():\n    let s = \"café 🚀\"\n    print(\"{}\", s)\n";
    assert!(compile_source("valid_utf8.sr", valid_utf8).is_ok());
    let valid_utf8_esc = "function f():\n    let x = \"\\é\"";
    let _ = compile_source("valid_utf8_esc.sr", valid_utf8_esc);

    // 50,000 chained unary prefixes must fail cleanly without stack overflow.
    let mut unary_flood = String::from("function main():\n    let x = ");
    unary_flood.push_str(&"not ".repeat(50_000));
    unary_flood.push_str("true\n");
    assert!(compile_source("unary_flood.sr", &unary_flood).is_err());

    // Empty token slice must not panic in parser.
    assert!(simplerust_parser::parse(&[]).is_ok());
}

#[test]
fn deterministic_prng_fuzz_corpus_never_panics() {
    let tokens = [
        "function ",
        "public ",
        "let ",
        "mutable ",
        "borrow ",
        "try ",
        "if ",
        "elif ",
        "else:",
        "while ",
        "for ",
        "in ",
        "match ",
        "case ",
        "struct ",
        "enum ",
        "implement ",
        "import ",
        "return ",
        "pass",
        "break",
        "continue",
        "    ",
        "\n",
        ":",
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        ".",
        ",",
        "=",
        "+",
        "-",
        "*",
        "/",
        "\"abc\"",
        "123",
        "x",
        "y",
        "true",
        "false",
        "#",
    ];

    let mut state: u64 = 0x5EED_CAFE_BABE_1234;
    for case_idx in 0..1000 {
        let mut input = String::new();
        let len = ((state >> 16) % 48) + 1;
        for _ in 0..len {
            // xorshift64*
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let idx = (state.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % tokens.len();
            input.push_str(tokens[idx]);
        }
        let _ = compile_source(&format!("fuzz_{case_idx}.sr"), &input);
    }
}

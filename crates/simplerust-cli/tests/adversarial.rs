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
    for case_idx in 0..10_000 {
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
        let _ = simplerust_format::format_source(&input);
        let _ = simplerust_reverse::convert_rust_to_simplerust(&input);
        if case_idx % 20 == 0 {
            let lsp_payload = format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"raw":"{}"}}}}"#,
                input
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
            );
            let mut framed = Vec::new();
            let _ = simplerust_cli::lsp::write_lsp_frame(&mut framed, &lsp_payload);
            let mut reader = std::io::BufReader::new(std::io::Cursor::new(framed));
            let mut out = Vec::new();
            let _ = simplerust_cli::lsp::handle_lsp_io(&mut reader, &mut out);
        }
    }
}

#[test]
fn security_boundaries_block_injection_traversal_and_unsafe_code() {
    let work = simplerust_cli::TempDir::new("sec_audit").expect("temp dir");

    // 1. Unsafe workspace member path traversal (`..` and absolute paths) rejected.
    let bad_ws = work.path.join("bad_ws");
    std::fs::create_dir_all(&bad_ws).expect("bad_ws");
    std::fs::write(
        bad_ws.join("simplerust.toml"),
        "[workspace]\nmembers = [\"../outside\"]\n",
    )
    .expect("write bad manifest");
    assert!(simplerust_cli::build_cargo_project(&bad_ws, false).is_err());

    // 2. TOML injection / invalid package names rejected by new_project and Cargo bridge.
    assert!(simplerust_cli::new_project(&work.path, "evil\";\n[dependencies]").is_err());
    assert!(simplerust_cli::new_project(&work.path, "../escape").is_err());
    assert!(simplerust_cli::new_project(&work.path, "123numeric").is_err());

    // 3. Oversized LSP Content-Length header rejected without large allocation.
    let huge_frame = b"Content-Length: 999999999\r\n\r\n{}".to_vec();
    let mut reader = std::io::BufReader::new(std::io::Cursor::new(huge_frame));
    assert!(simplerust_cli::lsp::read_lsp_frame(&mut reader).is_err());

    // 4. Every workspace Cargo.toml or crate enforces zero unsafe code.
    let root_toml = std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("Cargo.toml"),
    )
    .expect("read root Cargo.toml");
    assert!(root_toml.contains("unsafe_code = \"forbid\""));
}

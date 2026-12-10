#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(src) = std::str::from_utf8(data) {
        if let Ok(tokens) = simplerust_lexer::lex(src) {
            if let Ok(program) = simplerust_parser::parse(&tokens) {
                let _ = simplerust_codegen::generate(&program);
            }
        }
    }
});

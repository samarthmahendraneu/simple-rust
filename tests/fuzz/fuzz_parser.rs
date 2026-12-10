#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(src) = std::str::from_utf8(data) {
        if let Ok(tokens) = simplerust_lexer::lex(src) {
            let _ = simplerust_parser::parse(&tokens);
        }
    }
});

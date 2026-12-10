#![no_main]
use libfuzzer_sys::fuzz_target;
use std::io::BufReader;

fuzz_target!(|data: &[u8]| {
    let mut reader = BufReader::new(data);
    let mut out = Vec::new();
    let _ = simplerust_cli::lsp::handle_lsp_io(&mut reader, &mut out);
});

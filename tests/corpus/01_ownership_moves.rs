fn consume_len(s: String) -> usize {
    return s.len();
}

pub fn main() {
    let msg = String::from("ownership");
    let n = consume_len(msg);
    println!("len={}", n);
}

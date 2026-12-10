/* Leading corpus block comment */
pub fn combine(
    a: i32, // first value
    b: i32, // second value
) -> i32 {
    let out = a * 2 + b; // linear blend
    return out;
}

pub fn main() {
    println!("comb={}", combine(5, 8));
}

fn first_part<'a>(left: &'a str, _right: &'a str) -> &'a str {
    return left;
}

pub fn main() {
    let chosen = first_part("alpha", "beta");
    println!("chosen={}", chosen);
}

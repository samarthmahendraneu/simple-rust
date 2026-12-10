struct Meters(i32);

pub fn main() {
    let d = Meters(42);
    println!("m={}", d.0);
}

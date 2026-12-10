fn classify(n: i32) -> &'static str {
    match n {
        x if x < 0 => {
            return "neg";
        }
        x if x % 2 == 0 => {
            return "even";
        }
        _ => {
            return "odd";
        }
    }
}

pub fn main() {
    println!("{} {} {}", classify(-3), classify(8), classify(9));
}

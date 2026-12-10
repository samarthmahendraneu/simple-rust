fn bucket(code: i32) -> i32 {
    match code {
        1 | 2 | 3 => {
            return 10;
        }
        4 | 5 => {
            return 20;
        }
        _ => {
            return 99;
        }
    }
}

pub fn main() {
    println!("{} {} {}", bucket(2), bucket(5), bucket(8));
}

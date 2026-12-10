extern "C" {
    fn abs(n: i32) -> i32;
}

pub fn main() {
    let mut res = 0;
    unsafe {
        res = abs(-42);
    }
    println!("abs={}", res);
}

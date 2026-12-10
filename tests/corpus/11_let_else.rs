fn unwrap_plus(opt: Option<i32>, add: i32) -> i32 {
    let Some(v) = opt else {
        return 0;
    };
    return v + add;
}

pub fn main() {
    println!("{} {}", unwrap_plus(Some(10), 5), unwrap_plus(None, 5));
}

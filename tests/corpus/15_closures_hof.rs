fn apply_twice<F>(f: F, x: i32) -> i32
where
    F: Fn(i32) -> i32,
{
    return f(f(x));
}

pub fn main() {
    let inc = |n: i32| n + 5;
    println!("res={}", apply_twice(inc, 10));
}

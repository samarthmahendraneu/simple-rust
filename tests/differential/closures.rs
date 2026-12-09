fn apply_twice(x: i32, f: &dyn Fn(i32) -> i32) -> i32 {
    f(f(x))
}

pub fn main() {
    let base = 3;
    let inc = move |n: i32| n + base;
    let doubled: Vec<i32> = [1, 2, 3].into_iter().map(|v| v * 10).collect();
    println!("{} {} {}", apply_twice(4, &inc), doubled[0], doubled[2]);
}

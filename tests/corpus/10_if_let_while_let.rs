pub fn main() {
    let mut stack = vec![1, 2, 3];
    let mut sum = 0;
    while let Some(v) = stack.pop() {
        sum += v;
    }
    if let Some(val) = Some(sum) {
        println!("sum={}", val);
    }
}

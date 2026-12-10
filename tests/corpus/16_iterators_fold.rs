pub fn main() {
    let nums = [1, 2, 3, 4, 5];
    let total: i32 = nums.iter().map(|x| x * 2).filter(|x| *x > 4).sum();
    println!("total={}", total);
}

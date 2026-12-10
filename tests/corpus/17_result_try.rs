fn checked_half(n: i32) -> Result<i32, &'static str> {
    if n % 2 != 0 {
        return Err("odd");
    }
    return Ok(n / 2);
}

fn process(n: i32) -> Result<i32, &'static str> {
    let h = checked_half(n)?;
    return Ok(h + 1);
}

pub fn main() {
    println!("{:?} {:?}", process(10), process(7));
}

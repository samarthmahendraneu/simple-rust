fn step_one(x: i32) -> Result<i32, &'static str> {
    if x < 0 {
        return Err("neg");
    }
    Ok(x + 1)
}

fn step_two(x: i32) -> Result<i32, &'static str> {
    let v = step_one(x)?;
    Ok(v * 10)
}

pub fn main() {
    for input in [-1, 0, 5] {
        match step_two(input) {
            Ok(val) => println!("ok={}", val),
            Err(msg) => println!("err={}", msg),
        }
    }
}

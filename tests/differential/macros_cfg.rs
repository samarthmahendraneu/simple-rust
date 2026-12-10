macro_rules! scale_by {
    ($name:ident, $k:expr) => {
        fn $name(v: i32) -> i32 {
            v * $k
        }
    };
}

macro_rules! pair_sum {
    ($a:expr, $b:expr) => {
        ($a + $b)
    };
}

scale_by!(quad, 4);

#[cfg(any(target_pointer_width = "64", target_pointer_width = "32"))]
fn arch_ok() -> i32 {
    100
}

pub fn main() {
    let total = pair_sum!(quad(6), arch_ok());
    println!("total={}", total);
}

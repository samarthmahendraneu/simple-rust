#[derive(Debug, PartialEq)]
struct Buf<const N: usize> {
    items: [i32; N],
}

impl<const N: usize> Buf<N> {
    fn size(&self) -> usize {
        N
    }
}

extern "C" fn double_c(x: i32) -> i32 {
    x * 2
}

pub fn main() {
    let b1 = Buf { items: [3; 4] };
    let b2 = Buf { items: [3, 3, 3, 3] };
    let mut out = 0;
    unsafe {
        out = double_c(b1.items[0]);
    }
    println!("{} {} {}", b1 == b2, b1.size(), out);
}

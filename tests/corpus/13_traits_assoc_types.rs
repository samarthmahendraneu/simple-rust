trait Measurable {
    type Output;
    fn measure(&self) -> Self::Output;
}

struct SpanLen {
    len: i32,
}

impl Measurable for SpanLen {
    type Output = i32;
    fn measure(&self) -> Self::Output {
        return self.len;
    }
}

pub fn main() {
    let s = SpanLen { len: 64 };
    println!("m={}", s.measure());
}

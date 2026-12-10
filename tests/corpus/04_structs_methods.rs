struct Counter {
    val: i32,
}

impl Counter {
    fn new(start: i32) -> Self {
        return Counter { val: start };
    }

    fn bump(&mut self, delta: i32) -> i32 {
        self.val += delta;
        return self.val;
    }
}

pub fn main() {
    let mut c = Counter::new(10);
    println!("c={}", c.bump(7));
}

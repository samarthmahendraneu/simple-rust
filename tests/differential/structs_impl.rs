struct Accumulator {
    total: i32,
}

impl Accumulator {
    fn new() -> Accumulator {
        Accumulator { total: 0 }
    }

    fn add(&mut self, n: i32) {
        self.total += n;
    }

    fn get(&self) -> i32 {
        self.total
    }
}

pub fn main() {
    let mut acc = Accumulator::new();
    acc.add(10);
    acc.add(25);
    println!("total={}", acc.get());
}

trait Computable {
    type Value;
    fn compute(&self) -> Self::Value;
}

struct Pair {
    a: i32,
    b: i32,
}

impl Computable for Pair {
    type Value = i32;
    fn compute(&self) -> i32 {
        self.a + self.b
    }
}

fn eval_dyn(item: &dyn Computable<Value = i32>) -> i32 {
    item.compute()
}

pub fn main() {
    let p = Pair { a: 19, b: 23 };
    println!("{}", eval_dyn(&p));
}

#[derive(Debug, Clone, PartialEq)]
struct Counter {
    value: i32,
}

enum Action {
    Add(i32),
    Reset,
}

impl Counter {
    fn new(start: i32) -> Counter {
        return Counter { value: start };
    }

    fn apply(&mut self, act: Action) {
        match act {
            Action::Add(delta) => self.value += delta,
            Action::Reset => self.value = 0,
        }
    }
}

pub fn main() {
    let mut c = Counter::new(10);
    c.apply(Action::Add(32));
    let nums = Vec::<i32>::new();
    let doubled: Vec<i32> = [1, 2, 3].into_iter().map(|x| x * 2).collect();
    println!("{} {} {}", c.value, nums.len(), doubled[2]);
}

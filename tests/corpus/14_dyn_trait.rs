trait Greeter {
    fn greet(&self) -> &'static str;
}

struct Formal;

impl Greeter for Formal {
    fn greet(&self) -> &'static str {
        return "good day";
    }
}

fn say(g: &dyn Greeter) {
    println!("{}", g.greet());
}

pub fn main() {
    let f = Formal;
    say(&f);
}

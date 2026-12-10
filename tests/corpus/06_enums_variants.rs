enum Event {
    Ping,
    Code(i32),
    Pair { a: i32, b: i32 },
}

pub fn main() {
    let items = [Event::Ping, Event::Code(5), Event::Pair { a: 3, b: 4 }];
    let mut total = 0;
    for ev in items {
        match ev {
            Event::Ping => {
                total += 1;
            }
            Event::Code(n) => {
                total += n;
            }
            Event::Pair { a, b } => {
                total += a + b;
            }
        }
    }
    println!("total={}", total);
}

enum State {
    Idle,
    Running(i32),
    Done(i32),
}

fn step(st: State) -> State {
    match st {
        State::Idle => {
            return State::Running(1);
        }
        State::Running(n) if n < 4 => {
            return State::Running(n + 1);
        }
        State::Running(n) => {
            return State::Done(n * 10);
        }
        State::Done(v) => {
            return State::Done(v);
        }
    }
}

pub fn main() {
    let mut cur = State::Idle;
    for _i in 0..5 {
        cur = step(cur);
    }
    if let State::Done(v) = cur {
        println!("done={}", v);
    }
}

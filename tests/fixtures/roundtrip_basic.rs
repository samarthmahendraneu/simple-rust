use std::collections::HashMap;

fn add_bonus(score: &mut i32, bonus: i32) {
    *score += bonus;
}

pub fn main() {
    let mut scores = Vec::<i32>::new();
    scores.push(10);
    scores.push(20);
    let mut total = 0;
    for s in scores {
        total += s;
    }
    add_bonus(&mut total, 5);
    let mut map = HashMap::<&str, i32>::new();
    map.insert("total", total);
    if total == 35 && true {
        println!("roundtrip={}", total);
    }
}

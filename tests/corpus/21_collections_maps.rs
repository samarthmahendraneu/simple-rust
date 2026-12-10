use std::collections::BTreeMap;

pub fn main() {
    let mut map = BTreeMap::new();
    map.insert("alpha", 1);
    map.insert("beta", 2);
    let mut sum = 0;
    for (_k, v) in map {
        sum += v;
    }
    println!("map_sum={}", sum);
}

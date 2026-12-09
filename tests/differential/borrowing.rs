fn double_in_place(v: &mut Vec<i32>) {
    for i in 0..v.len() {
        v[i] *= 2;
    }
}

fn sum_slice(v: &Vec<i32>) -> i32 {
    let mut total = 0;
    for item in v {
        total += *item;
    }
    total
}

pub fn main() {
    let mut nums = Vec::<i32>::new();
    nums.push(1);
    nums.push(2);
    nums.push(3);
    double_in_place(&mut nums);
    println!("sum={}", sum_slice(&nums));
}

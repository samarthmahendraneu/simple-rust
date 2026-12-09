fn dot2(a: [i32; 2], b: [i32; 2]) -> i32 {
    a[0] * b[0] + a[1] * b[1]
}

fn swap_pair(p: (i32, i32)) -> (i32, i32) {
    (p.1, p.0)
}

pub fn main() {
    let x: [i32; 2] = [3, 4];
    let y: [i32; 2] = [2; 2];
    let swapped = swap_pair((10, 20));
    println!("{} {} {}", dot2(x, y), swapped.0, swapped.1);
}

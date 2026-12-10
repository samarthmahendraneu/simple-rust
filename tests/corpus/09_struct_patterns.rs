struct Coord {
    x: i32,
    y: i32,
}

pub fn main() {
    let p = Coord { x: 11, y: 22 };
    match p {
        Coord { x, y: 22 } => {
            println!("x={}", x);
        }
        Coord { x, .. } => {
            println!("other={}", x);
        }
    }
}

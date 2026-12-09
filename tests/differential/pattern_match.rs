enum Shape {
    Circle(i32),
    Rect(i32, i32),
}

fn rough_area(s: &Shape) -> i32 {
    match s {
        Shape::Circle(r) => 3 * (*r) * (*r),
        Shape::Rect(w, h) => (*w) * (*h),
    }
}

pub fn main() {
    let c = Shape::Circle(4);
    let r = Shape::Rect(5, 6);
    println!("{} {}", rough_area(&c), rough_area(&r));
}

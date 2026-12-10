use std::sync::{Arc, Mutex};
use std::thread;

fn add_amount(acc: Arc<Mutex<i32>>, v: i32) {
    let mut g = acc.lock().unwrap();
    *g += v;
}

pub fn main() {
    let total = Arc::new(Mutex::new(0));
    let a1 = Arc::clone(&total);
    let a2 = Arc::clone(&total);
    let h1 = thread::spawn(move || add_amount(a1, 15));
    let h2 = thread::spawn(move || add_amount(a2, 27));
    h1.join().unwrap();
    h2.join().unwrap();
    println!("sum={}", *total.lock().unwrap());
}

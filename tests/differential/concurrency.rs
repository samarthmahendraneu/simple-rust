use std::sync::{mpsc, Arc, Mutex};
use std::thread;

pub fn main() {
    let acc = Arc::new(Mutex::new(0));
    let (tx, rx) = mpsc::channel();

    let mut workers = Vec::new();
    for i in 1..=4 {
        let acc_ref = Arc::clone(&acc);
        let tx_ref = tx.clone();
        let h = thread::spawn(move || {
            let mut g = acc_ref.lock().unwrap();
            *g += i * i;
            tx_ref.send(i * 2).unwrap();
        });
        workers.push(h);
    }

    drop(tx);
    for h in workers {
        h.join().unwrap();
    }

    let mut msgs = Vec::new();
    while let Ok(v) = rx.recv() {
        msgs.push(v);
    }
    msgs.sort();

    let sum = *acc.lock().unwrap();
    println!("sum={} msgs={:?}", sum, msgs);
}

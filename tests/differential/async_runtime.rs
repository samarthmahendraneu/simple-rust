use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

struct SimpleWake(i32);

impl Wake for SimpleWake {
    fn wake(self: Arc<Self>) {}
}

fn block_on<F>(fut: F) -> F::Output
where
    F: Future,
{
    let mut pinned = Box::pin(fut);
    let waker = Waker::from(Arc::new(SimpleWake(0)));
    let mut cx = Context::from_waker(&waker);
    loop {
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => {}
        }
    }
}

async fn add_offset(v: i32) -> i32 {
    v + 10
}

async fn compute_chain(x: i32) -> i32 {
    let first = add_offset(x).await;
    let second = add_offset(first * 2).await;
    second
}

pub fn main() {
    let res = block_on(compute_chain(5));
    println!("chain={}", res);
}

fn bubble_pass(arr: &mut [i32]) {
    let n = arr.len();
    for i in 0..n {
        for j in 0..(n - 1 - i) {
            if arr[j] > arr[j + 1] {
                let tmp = arr[j];
                arr[j] = arr[j + 1];
                arr[j + 1] = tmp;
            }
        }
    }
}

pub fn main() {
    let mut data = [5, 1, 4, 2, 8];
    bubble_pass(&mut data);
    println!("{:?}", data);
}

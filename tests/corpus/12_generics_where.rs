fn duplicate_pair<T>(v: &T) -> (T, T)
where
    T: Clone,
{
    return (v.clone(), v.clone());
}

pub fn main() {
    let p = duplicate_pair(&19);
    println!("{} {}", p.0, p.1);
}

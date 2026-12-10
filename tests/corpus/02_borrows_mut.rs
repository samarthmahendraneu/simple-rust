fn append_tag(target: &mut String, tag: &str) {
    target.push_str(tag);
}

pub fn main() {
    let mut s = String::from("core");
    append_tag(&mut s, "-v1");
    println!("s={}", s);
}

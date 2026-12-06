fn main() {
    let start = std::time::Instant::now();
    let n=std::hint::black_box(80_000_i64);
    let mut i=0_i64;
    let mut total=0_i64;
    while i<n {
        total=total.checked_add(i.checked_mul(i).unwrap()).unwrap().checked_add(5).unwrap();
        i=i.checked_add(1).unwrap();
    }
    let line=total.to_string();
    let elapsed=start.elapsed().as_nanos();
    println!("{line}");
    eprintln!("{elapsed}");
}

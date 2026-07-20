// Run lint::check in a tight in-process loop so sample(1) gets enough
// active stack frames to be meaningful. Args: <root> <iterations>
fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("root arg");
    let iters: usize = args.next().map(|s| s.parse().unwrap()).unwrap_or(500);
    eprintln!("running mast_lint::check x{} on {}", iters, root);
    let t0 = std::time::Instant::now();
    let mut findings = 0usize;
    for _ in 0..iters {
        let r = mast_lint::check(&root, None);
        findings = r.len();
    }
    let dt = t0.elapsed();
    eprintln!(
        "done: {:?} total, {:.3}ms/iter, last={} findings",
        dt,
        dt.as_secs_f64() * 1000.0 / iters as f64,
        findings
    );
}

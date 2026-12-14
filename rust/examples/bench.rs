// Final benchmark, Rust part. Same data and method as bench.cpp (C++):
// pools of distinct inputs, algorithms interleaved, best of 5 rounds.
// Run: cargo run --release --example bench -- results_rust.csv
use std::cmp::Ordering;
use std::io::Write;
use std::time::Instant;

struct Sm(u64);
impl Sm {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
}
const PAT: [&str; 11] = ["random", "sorted", "reversed", "nearly sorted (1%)", "few distinct (4)", "up-then-down",
    "sorted + random tail", "sorted, big first", "3 runs (up/down/up)", "random head + sorted", "reversed, equal keys"];
fn pattern(k: usize, n: i64, copy: i64) -> Vec<i64> {
    let mut r = Sm((1000 + k as i64 + 1000003 * copy) as u64);
    let mut a = vec![0i64; n as usize];
    for i in 0..n {
        a[i as usize] = match k {
            0 => (r.next() % 2_000_000_000) as i64,
            1 | 3 | 6 => i,
            2 => n - i,
            4 => (r.next() % 4) as i64,
            5 => if i < n / 2 { i } else { n - i },
            7 => i + 1,
            8 => if i < n / 3 { i } else if i < 2 * (n / 3) { n - i } else { i - n / 2 },
            9 => if i < n / 10 { (r.next() % n as u64) as i64 } else { i },
            _ => (n - i) / 4,
        };
    }
    if k == 3 {
        for _ in 0..n / 100 + 1 {
            let x = (r.next() % n as u64) as usize;
            let y = (r.next() % n as u64) as usize;
            a.swap(x, y);
        }
    }
    if k == 6 {
        for i in n - n / 20..n { a[i as usize] = (r.next() % n as u64) as i64; }
    }
    if k == 7 { a[0] = n + 5; }
    a
}
#[allow(clippy::derive_ord_xor_partial_ord)] // keep the plain f64 "<" (benchmark speed)
#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct F(f64);
impl Eq for F {}
impl Ord for F { fn cmp(&self, o: &Self) -> Ordering { self.0.partial_cmp(&o.0).unwrap() } }
#[derive(Clone, Copy)]
struct Rec { key: i32, _payload: [u8; 28] }
impl PartialEq for Rec { fn eq(&self, o: &Self) -> bool { self.key == o.key } }
impl Eq for Rec {}
impl PartialOrd for Rec { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Rec { fn cmp(&self, o: &Self) -> Ordering { self.key.cmp(&o.key) } }

const NAMES: [&str; 3] = ["Prefix Pivot Sort", "sort_unstable (ipnsort)", "sort (driftsort)"];
fn run_type<T: Ord + Clone>(out: &mut std::fs::File, tn: &str, sizes: &[i64], per_round: i64, conv: impl Fn(i64) -> T) {
    for &n in sizes {
        for k in 0..PAT.len() {
            let pool = (per_round / n).clamp(1, 64);
            let reps = (per_round / (n * pool)).max(1);
            let src: Vec<Vec<T>> = (0..pool).map(|p| pattern(k, n, p).into_iter().map(&conv).collect()).collect();
            let mut refv = src[0].clone();
            refv.sort();
            let mut work = src.clone();
            let mut best = [f64::MAX; NAMES.len()];
            for v in 0..NAMES.len() {
                let mut w = src[0].clone();
                sort_with(v, &mut w);
                if w != refv { eprintln!("WRONG {} {} {} {}", NAMES[v], tn, n, PAT[k]); }
            }
            for _round in 0..5 {
                for v in 0..NAMES.len() {
                    let mut tot = 0f64;
                    for _ in 0..reps {
                        for (w, s) in work.iter_mut().zip(src.iter()) { w.clone_from_slice(s); }
                        let t0 = Instant::now();
                        for w in work.iter_mut() { sort_with(v, w); }
                        tot += t0.elapsed().as_nanos() as f64;
                    }
                    let d = tot / (reps * pool * n) as f64;
                    if d < best[v] { best[v] = d; }
                }
            }
            for v in 0..NAMES.len() {
                writeln!(out, "Rust,rustc,{},{},\"{}\",{},{:.3}", tn, n, PAT[k], NAMES[v], best[v]).unwrap();
            }
            out.flush().unwrap();
            eprintln!("rust {} n={} {} done", tn, n, PAT[k]);
        }
    }
}
fn sort_with<T: Ord>(v: usize, w: &mut [T]) {
    match v {
        0 => prefix_pivot_sort::sort(w),
        1 => w.sort_unstable(),
        _ => w.sort(),
    }
}
fn main() {
    let path = std::env::args().nth(1).unwrap_or("results_rust.csv".into());
    let mut out = std::fs::File::create(path).unwrap();
    writeln!(out, "lang,compiler,type,n,pattern,algo,ns_per_element").unwrap();
    let s = [1000i64, 100_000, 1_000_000];
    run_type(&mut out, "int32", &s, 2_000_000, |x| x as i32);
    run_type(&mut out, "double", &s, 2_000_000, |x| F(x as f64 * 0.5 + 0.25));
    run_type(&mut out, "struct (32 bytes)", &s, 2_000_000, |x| Rec { key: x as i32, _payload: [(x & 0x7f) as u8; 28] });
    run_type(&mut out, "string", &[1000, 100_000], 600_000, |x| format!("item_{:010}", x));
}

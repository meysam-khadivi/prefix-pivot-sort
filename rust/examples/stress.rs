// Randomized correctness test of the final Rust version.
//  1) many patterns (the C++ test's), compared with std's sort: i32, i64, u8, f64 (total_cmp),
//     String, (key, id) pairs, Box<i32>; plus sort_i32_radix
//  2) panic safety: the comparison panics after k calls -> every element must still be there once
//  3) broken comparisons (a <= b, random answers, always true / false) -> must stay a permutation
// Usage: cargo run --release --example stress -- [seed] [tests]
use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
struct Rng(u64);
impl Rng { fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 } }
fn pattern(r: &mut Rng, t: i64) -> Vec<i32> {
    let n = 1 + (r.next() % (if t % 10 != 0 { 300 } else if t % 100 != 0 { 5000 } else { 100000 })) as i64;
    let m = 1 + (r.next() % (if t % 3 != 0 { 100000 } else { 1 + (t % 7) as u32 })) as i64;
    let pat = t % 16; let runs = 1 + (r.next() % 20) as i64; let rl = n / runs + 1;
    let mut a = vec![0i32; n as usize];
    for i in 0..n {
        a[i as usize] = (match pat {
            0 => r.next() as i64 % m, 1 => i, 2 => n - i, 3 => if i < n / 2 { i } else { n - i },
            4 => (i % 17) * (r.next() % 3) as i64, 5 => i + if r.next() % 10 == 0 { (r.next() % 50) as i64 } else { 0 },
            6 => (if (i / rl) % 2 == 1 { rl - i % rl } else { i % rl }) * (if m > 10 { 1 } else { 0 }) + if m < 5 { (r.next() % 2) as i64 } else { 0 },
            7 => i % rl, 8 => if i < n - n / 20 { i } else { r.next() as i64 % n },
            9 => if i < n / 10 { r.next() as i64 % n } else { i },
            10 => if (i / rl) % 3 == 1 { r.next() as i64 % m } else { i },
            11 => (r.next() as i64 % m) / (1 + (i % rl == 0) as i64),
            12 => (n - i) / (1 + t % 5),
            13 => if i < n / 3 { i * 3 } else { r.next() as i64 % (3 * n) },
            14 => if i > n - n / 3 { i } else { r.next() as i64 % n },
            _ => if (i / rl) % 2 == 1 { (rl - i % rl) / 2 } else { (i % rl) / 3 },
        }) as i32;
    }
    if pat == 11 && n > 1 {
        a.sort();
        let s = (r.next() as i64 % n) as usize; let e = s + (r.next() as i64 % (n - s as i64)) as usize;
        if r.next() % 2 == 1 { a[s..e].reverse() } else { a.rotate_left(s) }
    }
    a
}
thread_local!(static LIVE: Cell<i64> = Cell::new(0));
#[derive(Debug)]
struct Tracked { key: i32, id: usize }   // counts live objects: detects double drops / leaks
impl Tracked { fn new(key: i32, id: usize) -> Self { LIVE.with(|c| c.set(c.get() + 1)); Tracked { key, id } } }
impl Drop for Tracked { fn drop(&mut self) { LIVE.with(|c| c.set(c.get() - 1)); } }
fn check_perm(v: &[Tracked], n: usize) -> bool {
    let mut seen = vec![false; n];
    for x in v { if x.id >= n || seen[x.id] { return false; } seen[x.id] = true; }
    true
}
fn main() {
    std::panic::set_hook(Box::new(|_| {}));   // the panics below are intended
    let args: Vec<String> = std::env::args().collect();
    let mut r = Rng(0x9E3779B97F4A7C15 ^ args.get(1).map(|s| s.parse::<u64>().unwrap()).unwrap_or(1));
    let tests: i64 = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(300_000);
    let mut bad = 0i64;
    for t in 0..tests {
        let a = pattern(&mut r, t);
        let n = a.len();
        let mut b = a.clone(); b.sort();
        let mut c = a.clone(); prefix_pivot_sort::sort(&mut c);
        let mut d = a.clone(); prefix_pivot_sort::sort_i32_radix(&mut d);
        if c != b || d != b { if bad < 5 { println!("bad i32 t {} n {}", t, n); } bad += 1; }
        match t % 8 {
            0 => { let mut s: Vec<String> = a.iter().map(|x| format!("a-rather-long-string-{:010}", x)).collect();
                   let mut s2 = s.clone(); s2.sort(); prefix_pivot_sort::sort(&mut s); if s != s2 { bad += 1; } }
            1 => { let mut v: Vec<(i32, u32)> = a.iter().enumerate().map(|(i, &x)| (x, i as u32)).collect();
                   prefix_pivot_sort::sort_by_key(&mut v, |p| p.0);
                   let keys: Vec<i32> = v.iter().map(|p| p.0).collect();
                   let mut ids: Vec<u32> = v.iter().map(|p| p.1).collect(); ids.sort();
                   if keys != b || ids != (0..n as u32).collect::<Vec<_>>() { bad += 1; } }
            2 => { let mut v: Vec<f64> = a.iter().map(|&x| x as f64 * 0.5).collect(); prefix_pivot_sort::sort_by(&mut v, |x, y| x.total_cmp(y));
                   if v.iter().zip(&b).any(|(x, y)| *x != *y as f64 * 0.5) { bad += 1; } }
            3 => { let mut v: Vec<i64> = a.iter().map(|&x| x as i64 * 1_000_003).collect(); prefix_pivot_sort::sort_by(&mut v, |x, y| y.cmp(x));
                   if v.iter().rev().zip(&b).any(|(x, y)| *x != *y as i64 * 1_000_003) { bad += 1; } }
            4 => { let mut v: Vec<Box<i32>> = a.iter().map(|&x| Box::new(x)).collect(); prefix_pivot_sort::sort(&mut v);
                   if v.iter().zip(&b).any(|(x, y)| **x != *y) { bad += 1; } }
            5 => { let mut v: Vec<u8> = a.iter().map(|&x| x as u8).collect(); let mut w = v.clone(); w.sort(); prefix_pivot_sort::sort(&mut v); if v != w { bad += 1; } }
            _ => {}
        }
        // panic safety: the comparison panics after k calls
        if t % 5 == 0 {
            let mut v: Vec<Tracked> = a.iter().enumerate().map(|(i, &x)| Tracked::new(x, i)).collect();
            let limit = (r.next() as usize) % (8 * n + 1);
            let mut calls = 0usize;
            let res = catch_unwind(AssertUnwindSafe(|| {
                prefix_pivot_sort::sort_by_less(&mut v, |p, q| { calls += 1; if calls > limit { panic!("stop") } p.key < q.key });
            }));
            let _ = res;
            if !check_perm(&v, n) { if bad < 5 { println!("panic: not a permutation t {} n {}", t, n); } bad += 1; }
            drop(v);
            if LIVE.with(|c| c.get()) != 0 { println!("panic: double drop or leak t {}", t); bad += 1; LIVE.with(|c| c.set(0)); }
        }
        // broken comparisons must not break memory
        if t % 5 == 1 {
            let mode = (t / 5) % 4;
            let mut v: Vec<Tracked> = a.iter().enumerate().map(|(i, &x)| Tracked::new(x, i)).collect();
            let mut rr = Rng(t as u64 + 7);
            match mode {
                0 => prefix_pivot_sort::sort_by_less(&mut v, |p, q| p.key <= q.key),
                1 => prefix_pivot_sort::sort_by_less(&mut v, |_, _| rr.next() & 1 == 1),
                2 => prefix_pivot_sort::sort_by_less(&mut v, |_, _| true),
                _ => prefix_pivot_sort::sort_by_less(&mut v, |p, q| (p.key ^ q.key) & 4 == 0),  // not a total order at all
            }
            if !check_perm(&v, n) { if bad < 5 { println!("bad cmp {}: not a permutation t {} n {}", mode, t, n); } bad += 1; }
            if mode == 0 { let keys: Vec<i32> = v.iter().map(|p| p.key).collect(); if keys != b { bad += 1; } }   // "<=" still sorts
            drop(v);
            if LIVE.with(|c| c.get()) != 0 { println!("bad cmp: double drop or leak t {}", t); bad += 1; LIVE.with(|c| c.set(0)); }
        }
    }
    println!("tests={} bad={}", tests, bad);
    if bad > 0 { std::process::exit(1); }
}

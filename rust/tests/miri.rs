// Small test meant for Miri (cargo +nightly miri test): checks the unsafe code for
// undefined behaviour, double drops and leaks, also when the comparison panics or is not
// a total order. Heap-owning Strings make every wrong move visible.
use std::panic::{catch_unwind, AssertUnwindSafe};
struct Rng(u64);
impl Rng { fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 } }
fn data(r: &mut Rng, n: usize, pat: usize) -> Vec<i32> {
    (0..n as i32).map(|i| match pat {
        0 => (r.next() % 1000) as i32, 1 => i, 2 => n as i32 - i, 3 => if (i as usize) < n / 2 { i } else { n as i32 - i },
        4 => (r.next() % 4) as i32, 5 => if (i as usize) < n - n / 20 { i } else { (r.next() % n as u32) as i32 },
        6 => i % 37, 7 => if i % 100 < 50 { i } else { -i }, 8 => (n as i32 - i) / 3,
        _ => if (i as usize) < n / 3 { i * 3 } else { (r.next() % (3 * n as u32)) as i32 } }).collect()
}
#[test]
fn miri_sort() {
    let mut r = Rng(12345);
    for t in 0..40 {
        let n = [5usize, 30, 70, 200, 700, 2500][t % 6];
        let v = data(&mut r, n, t % 10);
        let mut s: Vec<String> = v.iter().map(|x| format!("{:06}", x + 100000)).collect();
        let mut s2 = s.clone(); s2.sort();
        prefix_pivot_sort::sort(&mut s);
        assert_eq!(s, s2);
        let mut w: Vec<u64> = v.iter().map(|&x| x as u64).collect();   // small type: Lomuto + networks
        let mut w2 = w.clone(); w2.sort();
        prefix_pivot_sort::sort(&mut w);
        assert_eq!(w, w2);
    }
}
#[test]
fn miri_panic_and_bad_cmp() {
    let mut r = Rng(777);
    for t in 0..36 {
        let n = [20usize, 70, 300, 1500][t % 4];
        let v = data(&mut r, n, t % 10);
        let mut s: Vec<String> = v.iter().map(|x| format!("{:06}", x + 100000)).collect();
        let mut sorted = s.clone(); sorted.sort();
        if t % 2 == 0 {
            let limit = (r.next() as usize) % (6 * n);
            let mut calls = 0;
            let _ = catch_unwind(AssertUnwindSafe(|| prefix_pivot_sort::sort_by_less(&mut s, |a, b| { calls += 1; if calls > limit { panic!() } a < b })));
        } else {
            let mut rr = Rng(t as u64 + 1);
            prefix_pivot_sort::sort_by_less(&mut s, |_, _| rr.next() & 1 == 0);
        }
        s.sort();
        assert_eq!(s, sorted, "elements lost or duplicated");
    }
}

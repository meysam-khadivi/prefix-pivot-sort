//! Prefix Pivot Sort, final version (Rust port of `prefix_pivot_sort.hpp`).
//!
//! An adaptive, unstable, in-place sort built on Meysam's 2007 quick sort
//! (pivot = last element of the sorted prefix, the "header" hint):
//!  - run scan: natural ascending runs and descending runs (equal keys
//!    allowed) are found, descending ones reversed; if runs cover most of
//!    the slice, the unsorted pieces are quick sorted and everything is
//!    merged with galloping merges (at most n/2 elements of extra memory);
//!  - quick sort core: sorted-prefix pivot (the 2007 idea), sorted-suffix pivot,
//!    ninther, branchless partitions (Lomuto with a cyclic permutation for
//!    small types, block partition otherwise), equal-key partition, sorting
//!    networks for small ranges of small types, pattern breaking and a heap
//!    sort fallback (worst case O(n log n)).
//!
//! Safety: like the standard library sorts, this never causes undefined
//! behaviour, whatever the comparison does: if it panics, the slice keeps
//! all its elements (in some order); if it is not a total order (for
//! example `a <= b`, or random answers), the result is unspecified but still
//! a permutation of the input and memory stays valid. All index loops are
//! bounded; every place that holds an element outside the slice has a
//! drop guard that puts it back.
//!
//! Credits: block partition after pdqsort (Orson Peters) / BlockQuicksort
//! (Edelkamp & Weiss); Lomuto cyclic partition and sorting networks after
//! the standard library's ipnsort (Lukas Bergdoll & Orson Peters);
//! galloping merge after Timsort (Tim Peters).
//!
//! Paper: M. Khadiviboroujeni, *Prefix Pivot Sort: Quicksort with a Sorted-Prefix Pivot, from a 2007 Student Idea to an Adaptive General-Purpose Sort*,
//! arXiv:2612.25605 (2026), <https://arxiv.org/abs/2612.25605>.
//!
//! # Example
//!
//! ```
//! let mut v = vec![5, 1, 4, 2, 3];
//! prefix_pivot_sort::sort(&mut v);
//! assert_eq!(v, [1, 2, 3, 4, 5]);
//!
//! let mut words = vec!["pear", "fig", "banana"];
//! prefix_pivot_sort::sort_by_key(&mut words, |w| w.len());
//! assert_eq!(words, ["fig", "pear", "banana"]);
//!
//! let mut xs = vec![2.5_f64, -1.0, 0.0];
//! prefix_pivot_sort::sort_by(&mut xs, f64::total_cmp);
//! assert_eq!(xs, [-1.0, 0.0, 2.5]);
//! ```
use core::cmp::Ordering;
use core::hint::select_unpredictable;
use core::mem::{self, ManuallyDrop, MaybeUninit};
use core::ptr;

const MINRUN: isize = 32;
const MAX_BLOCKS: usize = 256;
const MIN_GALLOP: isize = 7;
const BLOCK: isize = 64;
/// Lomuto writes every element: only for ranges that fit in the cache
/// (bigger ranges were 1.3-1.4x slower with few distinct keys)
const LOMUTO_MAX_BYTES: usize = 2 << 20;

/// "small" types use the Lomuto partition and the sorting-network small sort
#[inline(always)]
const fn is_small<T>() -> bool {
    mem::size_of::<T>() <= 16
}

#[inline(always)]
unsafe fn at<'a, T>(l: *mut T, i: isize) -> &'a T {
    &*l.offset(i)
}
#[inline(always)]
unsafe fn swp<T>(l: *mut T, i: isize, j: isize) {
    ptr::swap(l.offset(i), l.offset(j));
}
#[inline(always)]
unsafe fn reverse<T>(l: *mut T, a: isize, end: isize) {
    core::slice::from_raw_parts_mut(l.offset(a), (end - a) as usize).reverse();
}

// ---------------- drop guards ----------------
/// On drop (also during a panic) copies `src` to `dest`: puts back an element
/// that was taken out of the slice.
struct Hole<T> {
    src: *const T,
    dest: *mut T,
}
impl<T> Drop for Hole<T> {
    fn drop(&mut self) {
        unsafe { ptr::copy_nonoverlapping(self.src, self.dest, 1) }
    }
}
/// On drop copies `len` elements from `src` to `dest` (merge buffer -> slice).
struct HoleN<T> {
    src: *const T,
    dest: *mut T,
    len: usize,
}
impl<T> Drop for HoleN<T> {
    fn drop(&mut self) {
        unsafe { ptr::copy_nonoverlapping(self.src, self.dest, self.len) }
    }
}

// ---------------- small helpers ----------------
/// l[mn..i) is sorted: inserts l[i]. Returns how many elements moved.
#[inline(always)]
unsafe fn insert_tail<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mn: isize, i: isize, lt: &mut F) -> isize {
    let p = l.offset(i);
    if !lt(&*p, &*p.offset(-1)) {
        return 0;
    }
    let tmp = ManuallyDrop::new(ptr::read(p));
    let tp: *const T = &*tmp;
    let mut hole = Hole { src: tp, dest: p.offset(-1) };
    ptr::copy_nonoverlapping(p.offset(-1), p, 1);
    let mut k = i - 2;
    while k >= mn {
        let q = l.offset(k);
        if !lt(&*tp, &*q) {
            break;
        }
        ptr::copy_nonoverlapping(q, hole.dest, 1);
        hole.dest = q;
        k -= 1;
    }
    i - (k + 1)
    // `hole` is dropped here and writes tmp into its place
}
/// insertion sort of l[mn..=mx]; l[mn..=h] is already sorted
unsafe fn ins_sort<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mn: isize, mx: isize, h: isize, lt: &mut F) {
    let mut i = (if h < mn { mn } else { h }) + 1;
    while i <= mx {
        insert_tail(l, mn, i, lt);
        i += 1;
    }
}
/// insertion sort that gives up after moving 8 elements (pdqsort)
unsafe fn partial_ins<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mn: isize, mx: isize, lt: &mut F) -> bool {
    let mut moved = 0;
    let mut i = mn + 1;
    while i <= mx {
        moved += insert_tail(l, mn, i, lt);
        if moved > 8 {
            return false;
        }
        i += 1;
    }
    true
}
unsafe fn heap_sort<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mn: isize, mx: isize, lt: &mut F) {
    let a = l.offset(mn);
    let n = mx - mn + 1;
    let sift = |a: *mut T, mut root: isize, end: isize, lt: &mut F| loop {
        let mut c = 2 * root + 1;
        if c >= end {
            break;
        }
        if c + 1 < end && lt(at(a, c), at(a, c + 1)) {
            c += 1;
        }
        if !lt(at(a, root), at(a, c)) {
            break;
        }
        swp(a, root, c);
        root = c;
    };
    let mut i = n / 2;
    while i > 0 {
        i -= 1;
        sift(a, i, n, lt);
    }
    let mut end = n - 1;
    while end > 0 {
        swp(a, 0, end);
        sift(a, 0, end, lt);
        end -= 1;
    }
}
/// sorts l[a], l[b], l[c]; returns how many swaps were needed (0 = in order)
#[inline(always)]
unsafe fn sort3<T, F: FnMut(&T, &T) -> bool>(l: *mut T, a: isize, b: isize, c: isize, lt: &mut F) -> i32 {
    if is_small::<T>() {
        // branch free for small types (on random data these branches are coin flips)
        let k = cswap_at(l, a, b, lt) as i32;
        let k = k + cswap_at(l, b, c, lt) as i32;
        return k + cswap_at(l, a, b, lt) as i32;
    }
    let mut k = 0;
    if lt(at(l, b), at(l, a)) { swp(l, a, b); k += 1; }
    if lt(at(l, c), at(l, b)) { swp(l, b, c); k += 1; }
    if lt(at(l, b), at(l, a)) { swp(l, a, b); k += 1; }
    k
}

// ---------------- sorting networks (small types) ----------------
/// branch-free "swap if l[b] < l[a]", in place (no copy is ever compared)
#[inline(always)]
unsafe fn cswap<T, F: FnMut(&T, &T) -> bool>(v: *mut T, a: usize, b: usize, lt: &mut F) {
    let pa = v.add(a);
    let pb = v.add(b);
    let s = lt(&*pb, &*pa);
    let lo = select_unpredictable(s, pb, pa);
    let hi = select_unpredictable(s, pa, pb);
    let tmp = ManuallyDrop::new(ptr::read(hi));
    ptr::copy(lo, pa, 1);
    ptr::copy_nonoverlapping(&*tmp, pb, 1);
}
#[inline(always)]
unsafe fn cswap_at<T, F: FnMut(&T, &T) -> bool>(l: *mut T, a: isize, b: isize, lt: &mut F) -> bool {
    let pa = l.offset(a);
    let pb = l.offset(b);
    let s = lt(&*pb, &*pa);
    let lo = select_unpredictable(s, pb, pa);
    let hi = select_unpredictable(s, pa, pb);
    let tmp = ManuallyDrop::new(ptr::read(hi));
    ptr::copy(lo, pa, 1);
    ptr::copy_nonoverlapping(&*tmp, pb, 1);
    s
}
// optimal networks for 9 and 13 inputs (Bert Dobbelaere's list, as in ipnsort)
const NET9: [u8; 50] = [0,3,1,7,2,5,4,8,0,7,2,4,3,8,5,6,0,2,1,3,4,5,7,8,1,4,3,6,5,7,0,1,2,4,3,5,6,8,2,3,4,5,6,7,1,2,3,4,5,6];
const NET13: [u8; 90] = [0,12,1,10,2,9,3,7,5,11,6,8,1,6,2,3,4,11,7,9,8,10,0,4,1,2,3,6,7,8,9,10,11,12,4,6,5,9,8,11,10,12,0,5,3,8,4,7,6,11,9,10,0,1,2,5,6,9,7,8,10,11,1,3,2,4,5,6,9,10,1,2,3,4,5,7,6,8,2,3,4,5,6,7,8,9,3,4,5,6];
/// network + insertion sort of v[0..len)
unsafe fn sort_region<T, F: FnMut(&T, &T) -> bool>(v: *mut T, len: isize, lt: &mut F) {
    let mut pre = 1;
    if len >= 13 {
        let mut k = 0;
        while k < 90 { cswap(v, NET13[k] as usize, NET13[k + 1] as usize, lt); k += 2; }
        pre = 13;
    } else if len >= 9 {
        let mut k = 0;
        while k < 50 { cswap(v, NET9[k] as usize, NET9[k + 1] as usize, lt); k += 2; }
        pre = 9;
    }
    ins_sort(v, 0, len - 1, pre - 1, lt);
}
/// Merges the sorted halves of src[0..len) into dst from both ends at once
/// (bidirectional merge, quadsort / ipnsort). Reads stay inside src whatever
/// the comparison returns. Returns false if the comparison was inconsistent
/// (then dst must not be used). src is not modified.
unsafe fn bidir_merge<T, F: FnMut(&T, &T) -> bool>(src: *const T, len: usize, dst: *mut T, lt: &mut F) -> bool {
    let half = len / 2;
    let (mut a, mut b) = (src, src.add(half));
    let (mut ar, mut br) = (src.add(half - 1), src.add(len - 1));
    let (mut d, mut dr) = (dst, dst.add(len - 1));
    for _ in 0..half {
        let ta = !lt(&*b, &*a);
        ptr::copy_nonoverlapping(select_unpredictable(ta, a, b), d, 1);
        a = a.add(ta as usize);
        b = b.add(!ta as usize);
        d = d.add(1);
        let tr = lt(&*br, &*ar);
        ptr::copy_nonoverlapping(select_unpredictable(tr, ar, br), dr, 1);
        ar = ar.wrapping_sub(tr as usize);
        br = br.wrapping_sub(!tr as usize);
        dr = dr.wrapping_sub(1);
    }
    let a_end = ar.wrapping_add(1);
    let b_end = br.wrapping_add(1);
    if len & 1 != 0 {
        let ta = a < a_end;
        ptr::copy_nonoverlapping(if ta { a } else { b }, d, 1);
        if ta { a = a.add(1) } else { b = b.add(1) }
    }
    a == a_end && b == b_end
}
/// sorts l[mn..=mx], at most 32 elements (small types)
unsafe fn small_sort<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mn: isize, mx: isize, lt: &mut F) {
    let v = l.offset(mn);
    let len = mx - mn + 1;
    if len < 2 {
        return;
    }
    if len < 18 {
        sort_region(v, len, lt);
        return;
    }
    let half = len / 2;
    sort_region(v, half, lt);
    sort_region(v.offset(half), len - half, lt);
    let mut tmp = MaybeUninit::<[T; 32]>::uninit();
    let t = tmp.as_mut_ptr() as *mut T;
    if bidir_merge(v, len as usize, t, lt) {
        ptr::copy_nonoverlapping(t, v, len as usize);
    } else {
        ins_sort(v, 0, len - 1, 0, lt); // inconsistent comparison: v unchanged, just finish it
    }
}

// ---------------- partitions ----------------
// pivot l[s], partitions l[s+1..=e]: lt(x, pivot) goes left.
// Return (final pivot position, nothing had to move).

/// branchy Hoare partition (used when the samples say "nearly sorted")
unsafe fn hoare_part<T, F: FnMut(&T, &T) -> bool>(l: *mut T, s: isize, e: isize, lt: &mut F) -> (isize, bool) {
    let piv = at(l, s);
    let (mut i, mut j) = (s, e + 1);
    let mut already = true;
    loop {
        loop { i += 1; if !(i <= e && lt(at(l, i), piv)) { break; } }
        loop { j -= 1; if !(j > s && lt(piv, at(l, j))) { break; } }
        if i >= j { break; }
        swp(l, i, j);
        already = false;
    }
    swp(l, s, j);
    (j, already)
}
/// branchless block partition (BlockQuicksort, the version of pdqsort)
unsafe fn block_part<T, F: FnMut(&T, &T) -> bool>(l: *mut T, s: isize, e: isize, lt: &mut F) -> (isize, bool) {
    let piv = at(l, s);
    let mut first = s;
    let mut last = e + 1;
    loop { first += 1; if !(first <= e && lt(at(l, first), piv)) { break; } }
    loop { last -= 1; if !(last > first && !lt(at(l, last), piv)) { break; } }
    let already = first >= last;
    if !already {
        swp(l, first, last);
        first += 1;
        let mut off_l = [0u8; BLOCK as usize];
        let mut off_r = [0u8; BLOCK as usize];
        let ol = off_l.as_mut_ptr();
        let or = off_r.as_mut_ptr();
        let (mut base_l, mut base_r) = (first, last);
        let (mut nl, mut nr, mut sl, mut sr) = (0isize, 0isize, 0isize, 0isize);
        while first < last {
            let unknown = last - first;
            let lsplit = if nl == 0 { if nr == 0 { unknown / 2 } else { unknown } } else { 0 };
            let rsplit = if nr == 0 { unknown - lsplit } else { 0 };
            if lsplit >= BLOCK {
                let mut i = 0;
                while i < BLOCK {
                    for _ in 0..8 {
                        *ol.offset(nl) = i as u8; i += 1;
                        nl += !lt(at(l, first), piv) as isize; first += 1;
                    }
                }
            } else {
                for i in 0..lsplit {
                    *ol.offset(nl) = i as u8;
                    nl += !lt(at(l, first), piv) as isize; first += 1;
                }
            }
            if rsplit >= BLOCK {
                let mut i = 0;
                while i < BLOCK {
                    for _ in 0..8 {
                        i += 1; *or.offset(nr) = i as u8;
                        last -= 1; nr += lt(at(l, last), piv) as isize;
                    }
                }
            } else {
                for i in 1..=rsplit {
                    *or.offset(nr) = i as u8;
                    last -= 1; nr += lt(at(l, last), piv) as isize;
                }
            }
            // no comparison happens while elements move: nothing can panic here
            let num = if nl < nr { nl } else { nr };
            if num > 0 {
                let lp = l.offset(base_l);
                let rp = l.offset(base_r);
                let oo_l = ol.offset(sl);
                let oo_r = or.offset(sr);
                if nl == nr {
                    for k in 0..num {
                        ptr::swap(lp.offset(*oo_l.offset(k) as isize), rp.offset(-(*oo_r.offset(k) as isize)));
                    }
                } else {
                    let tmp = ptr::read(lp.offset(*oo_l as isize));
                    ptr::copy_nonoverlapping(rp.offset(-(*oo_r as isize)), lp.offset(*oo_l as isize), 1);
                    for k in 1..num {
                        ptr::copy_nonoverlapping(lp.offset(*oo_l.offset(k) as isize), rp.offset(-(*oo_r.offset(k - 1) as isize)), 1);
                        ptr::copy_nonoverlapping(rp.offset(-(*oo_r.offset(k) as isize)), lp.offset(*oo_l.offset(k) as isize), 1);
                    }
                    ptr::write(rp.offset(-(*oo_r.offset(num - 1) as isize)), tmp);
                }
            }
            nl -= num; nr -= num; sl += num; sr += num;
            if nl == 0 { sl = 0; base_l = first; }
            if nr == 0 { sr = 0; base_r = last; }
        }
        if nl > 0 {
            while nl > 0 {
                nl -= 1; last -= 1;
                swp(l, base_l + *ol.offset(sl + nl) as isize, last);
            }
            first = last;
        }
        if nr > 0 {
            while nr > 0 {
                nr -= 1;
                swp(l, base_r - *or.offset(sr + nr) as isize, first);
                first += 1;
            }
        }
    }
    let pp = first - 1;
    swp(l, s, pp);
    (pp, already)
}
/// On drop writes the element held in `value` into `pos` (Lomuto's gap).
struct Gap<T> {
    pos: *mut T,
    value: *const T,
}
impl<T> Drop for Gap<T> {
    fn drop(&mut self) {
        unsafe { ptr::copy_nonoverlapping(self.value, self.pos, 1) }
    }
}
/// branchless Lomuto partition with a cyclic permutation (Bergdoll & Peters,
/// ipnsort): 1 comparison and 2 moves per element, no branch. Small types.
#[allow(unused_assignments)]
unsafe fn lomuto_part<T, F: FnMut(&T, &T) -> bool>(l: *mut T, s: isize, e: isize, lt: &mut F) -> (isize, bool) {
    let piv = at(l, s);
    let mut first = s;
    let mut last = e + 1;
    loop { first += 1; if !(first <= e && lt(at(l, first), piv)) { break; } }
    loop { last -= 1; if !(last > first && !lt(at(l, last), piv)) { break; } }
    let already = first >= last;
    if !already {
        // Lomuto over l[first..=last]
        let v = l.offset(first);
        let end = l.offset(last + 1);
        let mut gap_value = ManuallyDrop::new(ptr::read(v));
        let gv: *mut T = &mut *gap_value;
        let mut gap = Gap { pos: v, value: gv };
        let mut num_lt = 0usize;
        let mut right = v.add(1);
        macro_rules! step {
            () => {{
                let r_lt = lt(&*right, piv);
                let left = v.add(num_lt);
                ptr::copy(left, gap.pos, 1);
                ptr::copy_nonoverlapping(right, left, 1);
                gap.pos = right;
                num_lt += r_lt as usize;
                right = right.add(1);
            }};
        }
        let unroll_end = end.sub(1); // the region has >= 2 elements
        while right < unroll_end {
            step!();
            step!();
        }
        if right < end {
            step!();
        }
        // last: the element taken out at the start
        let r_lt = lt(&*gv, piv);
        let left = v.add(num_lt);
        ptr::copy(left, gap.pos, 1);
        ptr::copy_nonoverlapping(gv, left, 1);
        num_lt += r_lt as usize;
        mem::forget(gap);
        first += num_lt as isize;
    }
    let pp = first - 1;
    swp(l, s, pp);
    (pp, already)
}
#[inline(always)]
unsafe fn bl_part<T, F: FnMut(&T, &T) -> bool>(l: *mut T, s: isize, e: isize, lt: &mut F, fast: bool) -> (isize, bool) {
    if is_small::<T>() && fast && (e - s) as usize * mem::size_of::<T>() <= LOMUTO_MAX_BYTES {
        lomuto_part(l, s, e, lt)
    } else {
        block_part(l, s, e, lt)
    }
}

// ---------------- quick sort core ----------------
/// Sorts l[mn..=mx]. l[mn..=h] is known sorted (header), l[t..=mx] is known
/// sorted (trailer; t > mx = nothing known). leftmost = no pivot before mn.
/// mixed = an enclosing range already showed disorder: skip the suffix scan.
#[allow(clippy::too_many_arguments)]
unsafe fn core<T, F: FnMut(&T, &T) -> bool>(
    l: *mut T, mut mn: isize, mut mx: isize, mut h: isize, mut t: isize, mut budget: i32,
    mut allow_prefix: bool, mut leftmost: bool, mut mixed: bool, lt: &mut F,
) {
    let small_limit: isize = if is_small::<T>() { 32 } else { 24 };
    let mut allow_suffix = !mixed;
    loop {
        let n = mx - mn + 1;
        if n <= small_limit {
            if is_small::<T>() {
                // sorting network, unless the range is half sorted already
                let mut p = if h < mn { mn } else { h };
                while p < mx && !lt(at(l, p + 1), at(l, p)) { p += 1; }
                if p - mn + 1 < n / 2 {
                    small_sort(l, mn, mx, lt);
                    return;
                }
                h = p;
            }
            ins_sort(l, mn, mx, h, lt);
            return;
        }
        // 1) the sorted prefix (the 2007 idea)
        let mut p = if h < mn { mn } else { h };
        while p < mx && !lt(at(l, p + 1), at(l, p)) { p += 1; }
        if p == mx { return; }
        // 1b) whole range non-increasing (equal keys allowed) -> reverse
        if !mixed && !lt(at(l, mn), at(l, p)) {
            let mut q = p;
            while q < mx && !lt(at(l, q), at(l, q + 1)) { q += 1; }
            if q == mx { reverse(l, mn, mx + 1); return; }
        }
        let mut j;
        // 2a) prefix pivot (2007 idea): pivot = last element of the sorted prefix.
        //     4 samples of the rest: none above the pivot -> skip; samples in
        //     order -> branchy original partition; else branchless.
        if allow_prefix && (p - mn) >= n / 4 {
            let r = mx - p;
            let (a, b, c, d) = (p + 1 + r / 8, p + 1 + (3 * r) / 8, p + 1 + (5 * r) / 8, p + 1 + (7 * r) / 8);
            if lt(at(l, p), at(l, a)) || lt(at(l, p), at(l, b)) || lt(at(l, p), at(l, c)) || lt(at(l, p), at(l, d)) {
                if !lt(at(l, b), at(l, a)) && !lt(at(l, c), at(l, b)) && !lt(at(l, d), at(l, c)) {
                    let mut i = p;
                    j = mx + 1;
                    {
                        let num = at(l, p);
                        loop {
                            loop { i += 1; if i > mx || lt(num, at(l, i)) { break; } }
                            loop { j -= 1; if j <= p || lt(at(l, j), num) { break; } } // l[p+1] < num stops it
                            if i < j { swp(l, i, j); }
                            if i > j || j <= p { break; }
                        }
                    }
                    if j < p { j = p; }
                    swp(l, p, j);
                } else {
                    j = block_part(l, p, mx, lt).0;
                }
                if (mx - j) < (mx - p) / 8 { allow_prefix = false; }
                if j - mn < mx - j {
                    core(l, mn, j - 1, p - 1, mx + 1, budget, allow_prefix, leftmost, mixed, lt);
                    mn = j + 1; h = j + 1; t = mx + 1; leftmost = false;
                } else {
                    core(l, j + 1, mx, j + 1, mx + 1, budget, allow_prefix, false, mixed, lt);
                    mx = j - 1; h = p - 1; t = mx + 1;
                }
                continue;
            }
        }
        // 2b) sorted suffix ("trailer"): pivot = first (smallest) element of it
        if allow_suffix {
            let mut q = if t <= mx { t } else { mx };
            while q > p + 1 && !lt(at(l, q), at(l, q - 1)) { q -= 1; }
            let r = q - mn;
            let (a, b, c, d) = (mn + r / 8, mn + (3 * r) / 8, mn + (5 * r) / 8, mn + (7 * r) / 8);
            if (mx - q + 1) >= n / 4
                && (lt(at(l, a), at(l, q)) || lt(at(l, b), at(l, q)) || lt(at(l, c), at(l, q)) || lt(at(l, d), at(l, q)))
            {
                let i = if !lt(at(l, b), at(l, a)) && !lt(at(l, c), at(l, b)) && !lt(at(l, d), at(l, c)) {
                    let mut ii = mn - 1;
                    j = q;
                    {
                        let piv = at(l, q);
                        loop {
                            loop { ii += 1; if ii >= q || !lt(at(l, ii), piv) { break; } } // l[q] stops it
                            loop { j -= 1; if !(j >= mn && !lt(at(l, j), piv)) { break; } }
                            if ii >= j { break; }
                            swp(l, ii, j);
                        }
                    }
                    if ii < q { swp(l, ii, q); }
                    ii
                } else {
                    swp(l, mn, q); // pivot to the front, partition l[mn+1..=q]
                    block_part(l, mn, q, lt).0
                };
                // l[mn..i) < pivot = l[i] <= l[i+1..=q], l[q+1..=mx] sorted
                if (i - mn) < (q - mn) / 8 { allow_suffix = false; }
                let rmn = i + 1;
                let rt = if i < q { q + 1 } else { i + 1 };
                if i - mn < mx - i {
                    core(l, mn, i - 1, mn, i, budget, true, leftmost, mixed, lt);
                    if if rt > mx { rmn > mx } else { rt <= rmn } { return; }
                    mn = rmn; h = rmn; t = rt; leftmost = false;
                } else {
                    if rmn <= mx && rt > rmn { core(l, rmn, mx, rmn, rt, budget, true, false, mixed, lt); }
                    mx = i - 1; h = mn; t = mx + 1;
                }
                continue;
            }
        }
        // 2c) ninther / median of 3. disorder = swaps needed to sort the samples:
        //     0 = looks sorted (branchy Hoare), 1-2 = nearly sorted (block
        //     partition keeps the order), more = looks random.
        let m = mn + n / 2;
        let disorder = if n > 128 {
            let s = n / 8;
            sort3(l, mn, mn + s, mn + 2 * s, lt) + sort3(l, m - s, m, m + s, lt)
                + sort3(l, mx - 2 * s, mx - s, mx, lt) + sort3(l, mn + s, m, mx - s, lt)
        } else if sort3(l, mn, m, mx, lt) > 0 { 3 } else { 1 }; // 3 samples: never trust "sorted"
        swp(l, mn, m);
        if !leftmost && !lt(at(l, mn - 1), at(l, mn)) {
            // pivot == previous pivot: many equal keys; split them off, they are done
            let mut le = |a: &T, b: &T| !lt(b, a);
            j = bl_part(l, mn, mx, &mut le, true).0;
            mn = j + 1; h = j + 1; t = mx + 1;
            continue;
        }
        let mut fast = disorder > 2;
        if is_small::<T>() && fast {
            // Lomuto moves every element and destroys near-sortedness: also
            // check the local order (descents among adjacent pairs)
            let k_n: isize = if n > 128 { 16 } else { 4 };
            let step = (n - 2) / k_n;
            let mut dn = 0;
            for k in 0..k_n {
                let i = mn + k * step;
                dn += lt(at(l, i + 1), at(l, i)) as isize;
            }
            fast = dn >= k_n / 4;
        }
        let already;
        (j, already) = if disorder == 0 { hoare_part(l, mn, mx, lt) } else { bl_part(l, mn, mx, lt, fast) };
        if disorder > 0 { mixed = true; }
        let ln = j - mn;
        let rn = mx - j;
        let unbalanced = ln < n / 8 || rn < n / 8;
        if unbalanced {
            budget -= 1;
            if budget <= 0 { heap_sort(l, mn, mx, lt); return; } // guarantees O(n log n)
            if ln >= 24 { swp(l, mn, mn + ln / 4); swp(l, j - 1, j - ln / 4); }
            if rn >= 24 { swp(l, j + 1, j + 1 + rn / 4); swp(l, mx, mx - rn / 4); }
            mixed = false; // may be a pattern: look again
        }
        if already && !unbalanced && partial_ins(l, mn, j - 1, lt) && partial_ins(l, j + 1, mx, lt) { return; }
        if ln < rn {
            core(l, mn, j - 1, mn, j, budget, true, leftmost, mixed, lt);
            mn = j + 1; h = j + 1; t = mx + 1; leftmost = false;
        } else {
            core(l, j + 1, mx, j + 1, mx + 1, budget, true, false, mixed, lt);
            mx = j - 1; h = mn; t = mx + 1;
        }
        allow_prefix = true;
        allow_suffix = !mixed;
    }
}
unsafe fn sort_range<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mn: isize, mx: isize, h: isize, lt: &mut F) {
    let n = mx - mn + 1;
    if n < 2 { return; }
    let mut b = 1;
    while (1isize << b) < n { b += 1; }
    core(l, mn, mx, h, mx + 1, b, true, true, false, lt);
}

// ---------------- galloping merge (Timsort) ----------------
unsafe fn lb_left<T, F: FnMut(&T, &T) -> bool>(a: *const T, len: isize, key: &T, lt: &mut F) -> isize {
    let (mut lo, mut hi) = (0isize, 1isize);
    while hi <= len && lt(&*a.offset(hi - 1), key) { lo = hi; hi <<= 1; }
    if hi > len { hi = len; }
    while lo < hi { let m = lo + (hi - lo) / 2; if lt(&*a.offset(m), key) { lo = m + 1 } else { hi = m } }
    lo
}
unsafe fn ub_left<T, F: FnMut(&T, &T) -> bool>(a: *const T, len: isize, key: &T, lt: &mut F) -> isize {
    let (mut lo, mut hi) = (0isize, 1isize);
    while hi <= len && !lt(key, &*a.offset(hi - 1)) { lo = hi; hi <<= 1; }
    if hi > len { hi = len; }
    while lo < hi { let m = lo + (hi - lo) / 2; if lt(key, &*a.offset(m)) { hi = m } else { lo = m + 1 } }
    lo
}
unsafe fn lb_right<T, F: FnMut(&T, &T) -> bool>(a: *const T, len: isize, key: &T, lt: &mut F) -> isize {
    let mut k = 1isize;
    while k <= len && !lt(&*a.offset(len - k), key) { k <<= 1; }
    let mut lo = if k <= len { len - k + 1 } else { 0 };
    let mut hi = len - k / 2;
    while lo < hi { let m = lo + (hi - lo) / 2; if lt(&*a.offset(m), key) { lo = m + 1 } else { hi = m } }
    lo
}
unsafe fn ub_right<T, F: FnMut(&T, &T) -> bool>(a: *const T, len: isize, key: &T, lt: &mut F) -> isize {
    let mut k = 1isize;
    while k <= len && lt(key, &*a.offset(len - k)) { k <<= 1; }
    let mut lo = if k <= len { len - k + 1 } else { 0 };
    let mut hi = len - k / 2;
    while lo < hi { let m = lo + (hi - lo) / 2; if lt(key, &*a.offset(m)) { hi = m } else { lo = m + 1 } }
    lo
}
/// A = l[a..a+na) goes to buf, merged forward. The guard keeps
/// "l[d .. d+(na-pa)) is a hole for buf[pa..na)" so a panic loses nothing.
unsafe fn merge_lo<T, F: FnMut(&T, &T) -> bool>(l: *mut T, a: isize, na: isize, nb: isize, buf: *mut T, lt: &mut F) {
    ptr::copy_nonoverlapping(l.offset(a), buf, na as usize);
    let mut g = HoleN { src: buf, dest: l.offset(a), len: na as usize };
    let (mut d, mut pa, mut pb, eb) = (a, 0isize, a + na, a + na + nb);
    macro_rules! sync { () => { g.src = buf.offset(pa); g.dest = l.offset(d); g.len = (na - pa) as usize; } }
    while pa < na && pb < eb {
        let (mut ca, mut cb) = (0, 0);
        loop {
            if lt(at(l, pb), &*buf.offset(pa)) {
                ptr::copy_nonoverlapping(l.offset(pb), l.offset(d), 1); d += 1; pb += 1; sync!();
                ca = 0; cb += 1; if cb >= MIN_GALLOP || pb == eb { break; }
            } else {
                ptr::copy_nonoverlapping(buf.offset(pa), l.offset(d), 1); d += 1; pa += 1; sync!();
                cb = 0; ca += 1; if ca >= MIN_GALLOP || pa == na { break; }
            }
        }
        if pa == na || pb == eb { break; }
        loop {
            let k = ub_left(buf.offset(pa), na - pa, at(l, pb), lt);
            ptr::copy_nonoverlapping(buf.offset(pa), l.offset(d), k as usize); d += k; pa += k; sync!();
            if pa == na { break; }
            let k2 = lb_left(l.offset(pb), eb - pb, &*buf.offset(pa), lt);
            ptr::copy(l.offset(pb), l.offset(d), k2 as usize); d += k2; pb += k2; sync!();
            if pb == eb { break; }
            if k < MIN_GALLOP && k2 < MIN_GALLOP { break; }
        }
    }
    // the guard copies the rest of buf into place
}
/// B = l[a+na..a+na+nb) goes to buf, merged backward. The guard keeps
/// "l[pa+1 ..= d] is a hole for buf[0..=pb]".
unsafe fn merge_hi<T, F: FnMut(&T, &T) -> bool>(l: *mut T, a: isize, na: isize, nb: isize, buf: *mut T, lt: &mut F) {
    ptr::copy_nonoverlapping(l.offset(a + na), buf, nb as usize);
    let mut g = HoleN { src: buf, dest: l.offset(a + na), len: nb as usize };
    let (mut d, mut pa, mut pb) = (a + na + nb - 1, a + na - 1, nb - 1);
    macro_rules! sync { () => { g.dest = l.offset(pa + 1); g.len = (pb + 1) as usize; } }
    while pa >= a && pb >= 0 {
        let (mut ca, mut cb) = (0, 0);
        loop {
            if lt(&*buf.offset(pb), at(l, pa)) {
                ptr::copy_nonoverlapping(l.offset(pa), l.offset(d), 1); d -= 1; pa -= 1; sync!();
                cb = 0; ca += 1; if ca >= MIN_GALLOP || pa < a { break; }
            } else {
                ptr::copy_nonoverlapping(buf.offset(pb), l.offset(d), 1); d -= 1; pb -= 1; sync!();
                ca = 0; cb += 1; if cb >= MIN_GALLOP || pb < 0 { break; }
            }
        }
        if pa < a || pb < 0 { break; }
        loop {
            let k = (pa - a + 1) - ub_right(l.offset(a), pa - a + 1, &*buf.offset(pb), lt); // A elements > buf[pb]
            ptr::copy(l.offset(pa - k + 1), l.offset(d - k + 1), k as usize); d -= k; pa -= k; sync!();
            if pa < a { break; }
            let k2 = (pb + 1) - lb_right(buf, pb + 1, at(l, pa), lt); // B elements >= l[pa]
            ptr::copy_nonoverlapping(buf.offset(pb - k2 + 1), l.offset(d - k2 + 1), k2 as usize); d -= k2; pb -= k2; sync!();
            if pb < 0 { break; }
            if k < MIN_GALLOP && k2 < MIN_GALLOP { break; }
        }
    }
    let _ = d;
    // the guard copies buf[0..=pb] into l[pa+1 ..]
}
unsafe fn merge<T, F: FnMut(&T, &T) -> bool>(l: *mut T, mut a: isize, mut na: isize, mut nb: isize, buf: &mut Vec<T>, lt: &mut F) {
    if na == 0 || nb == 0 { return; }
    if !lt(at(l, a + na), at(l, a + na - 1)) { return; } // already in order
    let k = ub_left(l.offset(a), na, at(l, a + na), lt); // A elements <= B[0] stay
    a += k;
    na -= k;
    nb = lb_right(l.offset(a + na), nb, at(l, a + na - 1), lt); // B elements >= A[last] stay
    if na == 0 || nb == 0 { return; }
    let need = if na < nb { na } else { nb } as usize;
    if buf.capacity() < need { buf.reserve(need); } // len stays 0: raw storage only
    if na <= nb { merge_lo(l, a, na, nb, buf.as_mut_ptr(), lt) } else { merge_hi(l, a, na, nb, buf.as_mut_ptr(), lt) }
}

// ---------------- run scan ----------------
/// true: everything is sorted now; false: no useful runs (nothing changed
/// except reversed descending runs), first_end = end of the first ascending run
unsafe fn runs<T, F: FnMut(&T, &T) -> bool>(l: *mut T, n: isize, lt: &mut F, first_end: &mut isize) -> bool {
    let mut bs = [0isize; MAX_BLOCKS + 1];
    let mut bsorted = [false; MAX_BLOCKS + 1];
    let mut nb = 0usize;
    let maxb = (n / 128).clamp(4, MAX_BLOCKS as isize) as usize;
    let mut unsorted_total = 0isize;
    *first_end = 0;
    let mut open = false;
    let mut i = 0isize;
    while i < n {
        if i == n - 1 {
            if !open {
                if nb >= maxb { return false; }
                bs[nb] = i; bsorted[nb] = false; nb += 1;
            }
            break;
        }
        let mut j = i + 1;
        let desc;
        if lt(at(l, j), at(l, i)) {
            desc = true;
            j += 1;
            while j < n && !lt(at(l, j - 1), at(l, j)) { j += 1; } // non-increasing
        } else {
            j += 1;
            while j < n && !lt(at(l, j), at(l, j - 1)) { j += 1; } // non-decreasing
            if j < n && !lt(at(l, i), at(l, j - 1)) {
                // all equal so far, then a descent: a non-increasing run
                desc = true;
                while j < n && !lt(at(l, j - 1), at(l, j)) { j += 1; }
            } else {
                desc = false;
            }
        }
        let len = j - i;
        if i == 0 && (!desc || len >= MINRUN) { *first_end = j - 1; }
        if len >= MINRUN {
            if nb >= maxb { return false; }
            if desc { reverse(l, i, j); }
            bs[nb] = i; bsorted[nb] = true; nb += 1; open = false; i = j;
            continue;
        }
        if !open {
            if nb >= maxb { return false; }
            bs[nb] = i; bsorted[nb] = false; nb += 1; open = true;
        }
        // unsorted stretch: windows of 16, branch free. A run of >= MINRUN
        // covers a whole window: no descents (ascending) or no ascents (descending).
        let mut w = j;
        loop {
            if w + 16 > n { w = n; break; }
            if unsorted_total + (w - i) > n / 4 { return false; }
            let (mut dn, mut up) = (0i32, 0i32);
            for k in 0..15 {
                dn += lt(at(l, w + k + 1), at(l, w + k)) as i32;
                up += lt(at(l, w + k), at(l, w + k + 1)) as i32;
            }
            if dn == 0 { while w > j && !lt(at(l, w), at(l, w - 1)) { w -= 1; } break; }
            if up == 0 { while w > j && !lt(at(l, w - 1), at(l, w)) { w -= 1; } break; }
            w += 16;
        }
        unsorted_total += w - i;
        if unsorted_total > n / 4 { return false; }
        i = w;
    }
    bs[nb] = n;
    if nb == 1 && bsorted[0] { return true; }
    for k in 0..nb {
        if !bsorted[k] { sort_range(l, bs[k], bs[k + 1] - 1, bs[k], lt); }
    }
    let mut buf: Vec<T> = Vec::new();
    while nb > 1 {
        let mut best = 0;
        let mut bl = bs[2] - bs[0];
        for k in 1..nb - 1 {
            let s = bs[k + 2] - bs[k];
            if s < bl { bl = s; best = k; }
        }
        merge(l, bs[best], bs[best + 1] - bs[best], bs[best + 2] - bs[best + 1], &mut buf, lt);
        for k in best + 1..nb { bs[k] = bs[k + 1]; }
        nb -= 1;
    }
    true
}

unsafe fn sort_ptr<T, F: FnMut(&T, &T) -> bool>(l: *mut T, n: isize, lt: &mut F) {
    if n < 2 * MINRUN {
        sort_range(l, 0, n - 1, 0, lt);
        return;
    }
    let mut first_end = 0;
    if !runs(l, n, lt, &mut first_end) {
        sort_range(l, 0, n - 1, first_end, lt);
    }
}

/// Sorts with a "less than" function (like C++ `std::sort(first, last, lt)`).
pub fn sort_by_less<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], mut lt: F) {
    if v.len() < 2 || mem::size_of::<T>() == 0 {
        return;
    }
    // SAFETY: every index used below stays inside v; see the module docs
    unsafe { sort_ptr(v.as_mut_ptr(), v.len() as isize, &mut lt) }
}
/// Sorts in ascending order (like `slice::sort_unstable`).
pub fn sort<T: Ord>(v: &mut [T]) {
    sort_by_less(v, |a, b| a.lt(b));
}
/// Sorts with a comparison function (like `slice::sort_unstable_by`).
pub fn sort_by<T, F: FnMut(&T, &T) -> Ordering>(v: &mut [T], mut compare: F) {
    sort_by_less(v, |a, b| compare(a, b) == Ordering::Less);
}
/// Sorts with a key extraction function (like `slice::sort_unstable_by_key`).
pub fn sort_by_key<T, K: Ord, F: FnMut(&T) -> K>(v: &mut [T], mut f: F) {
    sort_by_less(v, |a, b| f(a).lt(&f(b)));
}

// ---------------- optional radix path for i32 ----------------
fn radix_i32(a: &mut [i32]) {
    let n = a.len();
    let mut tmp = vec![0i32; n];
    let mut src_is_a = true;
    for sh in (0..32).step_by(8) {
        let (src, dst): (&mut [i32], &mut [i32]) = if src_is_a { (&mut *a, &mut tmp[..]) } else { (&mut tmp[..], &mut *a) };
        let key = |x: i32| (((x as u32) ^ 0x8000_0000) >> sh) as usize & 255;
        let mut cnt = [0usize; 256];
        for &x in src.iter() { cnt[key(x)] += 1; }
        if cnt[key(src[0])] == n { continue; } // all the same digit
        let mut s = 0;
        for c in cnt.iter_mut() { let t = *c; *c = s; s += t; }
        for &x in src.iter() { let k = key(x); dst[cnt[k]] = x; cnt[k] += 1; }
        src_is_a = !src_is_a;
    }
    if !src_is_a { a.copy_from_slice(&tmp); }
}
/// 256 neighbour pairs: random data has ~50% descents and few equal pairs
fn looks_random(l: &[i32]) -> bool {
    let n = l.len();
    let (mut desc, mut eq) = (0, 0);
    for k in 0..256 {
        let i = k * (n - 2) / 255;
        desc += (l[i + 1] < l[i]) as i32;
        eq += (l[i + 1] == l[i]) as i32;
    }
    desc >= 96 && eq <= 8
}
/// Like `sort`, but large random-looking slices use an LSD radix sort
/// (n extra elements).
pub fn sort_i32_radix(v: &mut [i32]) {
    let n = v.len() as isize;
    if n < 2 { return; }
    let mut lt = |a: &i32, b: &i32| a < b;
    let l = v.as_mut_ptr();
    unsafe {
        if n < 2 * MINRUN { sort_range(l, 0, n - 1, 0, &mut lt); return; }
        let mut first_end = 0;
        if runs(l, n, &mut lt, &mut first_end) { return; }
        if n >= 2048 && first_end < n / 4 && looks_random(v) {
            radix_i32(v);
        } else {
            sort_range(v.as_mut_ptr(), 0, n - 1, first_end, &mut lt);
        }
    }
}

# prefix-pivot-sort

Prefix Pivot Sort for Rust: an adaptive, in-place, unstable sort. A quick sort that
takes its pivot from the sorted prefix of the range (the original 2007 idea),
combined with Timsort-style run detection and galloping merges, and the
branchless partitions of pdqsort and ipnsort. Worst case O(n log n).

```rust
let mut v = vec![5, 1, 4, 2, 3];
prefix_pivot_sort::sort(&mut v);                       // like slice::sort_unstable
prefix_pivot_sort::sort_by(&mut v, |a, b| b.cmp(a));   // like slice::sort_unstable_by
prefix_pivot_sort::sort_by_key(&mut v, |x| *x);        // like slice::sort_unstable_by_key
prefix_pivot_sort::sort_by_less(&mut v, |a, b| a < b); // "less than" function
```

`sort_i32_radix` sorts `i32` slices and switches to an LSD radix sort when the
data looks random (n extra elements).

**When to use it:** data that often has some order (sorted runs, sorted
prefixes or suffixes, reversed parts, few distinct keys). On such inputs it was
about 3x faster than `sort_unstable` in our benchmark. **On random numbers it
is slower** than `sort_unstable` (about 0.8x); on structs it is about equal.

**Safety:** like the standard library sorts, no undefined behaviour whatever
the comparison does. A panicking comparison leaves every element in the slice;
an inconsistent comparison gives an unspecified order. The unsafe code is
tested with Miri.

Minimum Rust version: 1.88. Not stable (equal elements may be reordered).

Paper: [arXiv:2612.25605](https://arxiv.org/abs/2612.25605) (*Prefix Pivot Sort: Quicksort with a Sorted-Prefix Pivot, from a 2007 Student Idea to an Adaptive General-Purpose Sort*).

More information, benchmarks for C++, Rust, Go and Pascal, and the history of
the algorithm: <https://github.com/meysam-khadivi/prefix-pivot-sort>.

## License

Licensed under either of Apache License, Version 2.0 or MIT license at your option.

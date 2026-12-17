# The Prefix Pivot Sort algorithm

This page describes the final version as implemented in
[`cpp/prefix_pivot_sort.hpp`](../cpp/prefix_pivot_sort.hpp). The Rust and Go versions follow the
same structure; the Pascal version leaves out the sorting networks and the
Lomuto partition (they only pay off with an optimizing C++/Rust compiler).
The [paper on arXiv](https://arxiv.org/abs/2612.25605) gives the full description, the history and
the measurements.

Notation: `l[mn..mx]` is the range being sorted, `lt(a, b)` is the "less than"
comparison.

## 1. Run scan (top level, n ≥ 64)

The array is scanned once for natural runs, as in Timsort:

- a non-decreasing run, or a non-increasing run (equal keys allowed), of at
  least `MINRUN = 32` elements is a *sorted block*; descending blocks are
  reversed in place;
- between runs, unsorted stretches are skipped in branch-free windows of 16
  elements, which detect where the next run starts;
- the scan gives up as soon as the unsorted stretches exceed n/4 elements or
  the number of blocks exceeds `clamp(n/128, 4, 256)`. On random data this
  happens early, so the cost is small.

If the scan succeeds, each unsorted block is sorted by the quick sort core,
then neighbouring blocks are merged, always the adjacent pair with the
smallest total size first. The merge is Timsort's galloping merge; its buffer
holds the smaller of the two runs, so at most n/2 elements.

If the scan fails, the quick sort core sorts the whole array. The end of the
first ascending run is passed to it as the initial *header*.

## 2. Quick sort core

`core(l, mn, mx, h, t, ...)` sorts `l[mn..mx]` knowing that `l[mn..h]` is
sorted (the header) and `l[t..mx]` is sorted (the trailer). It loops on the
larger part and recurses on the smaller one, so the stack depth is O(log n).

### 2a. Sorted prefix pivot (the 2007 idea)

Starting from the header, the sorted prefix `l[mn..p]` is extended. If it
reaches the end, the range is sorted. If the prefix covers at least n/4 of
the range, its last element `l[p]` is used as the pivot:

- every element of the prefix is `<=` the pivot, so only `l[p+1..mx]` is
  partitioned;
- the prefix acts as a sentinel, so the inner loop needs no bounds check;
- after the partition, the left part still starts with the sorted prefix up to
  `p - 1`: that index is passed down as its header, so the prefix is never
  scanned again.

Four samples of the rest decide how to partition: if none of them is above
the pivot, the split would be useless and the rule is skipped; if the samples
are in order, the rest is nearly sorted and the original 2007 Hoare-style
partition is used (few swaps, well predicted branches); otherwise the
branchless block partition.

If a prefix split peels off less than 1/8 of the range, the rule is switched
off for that range.

### 2b. Sorted suffix pivot

The mirror image: if the range ends with a sorted suffix of at least n/4
elements, its first (smallest) element is the pivot and only the part before
it is partitioned. The suffix scan is skipped once an enclosing range has
shown disorder.

### 2c. General case

- **Pivot:** ninther (median of three medians of three) for n > 128, median
  of three otherwise. The number of swaps needed to sort the samples is a
  cheap disorder estimate.
- **Partition:** samples in order → branchy Hoare partition (fast on nearly
  sorted data); some disorder → branchless block partition (BlockQuicksort,
  as in pdqsort); random-looking data of a small trivially copyable type in a
  range of at most 2 MB → branchless Lomuto partition with a cyclic
  permutation (as in Rust's ipnsort). Lomuto is enabled in C++ only with
  clang, in Rust always, in Go only for `Sort` on types of up to 8 bytes.
- **Equal keys:** if the pivot equals the element just before the range (the
  previous pivot), all keys equal to it are split off with a `<=` partition,
  and that part is finished.
- **Bad splits:** a split with less than 1/8 on one side costs one unit of a
  budget of about log2(n); a few elements are swapped to break patterns.
  When the budget is spent, the range is heap sorted, so the worst case is
  O(n log n).
- **Already partitioned:** if nothing had to move, a partial insertion sort
  (gives up after 8 moves) tries to finish both sides.
- **Small ranges** (≤ 32 elements for small types, ≤ 24 otherwise): sorting
  networks for 9 and 13 elements plus a bidirectional merge (small types),
  insertion sort otherwise. Ranges that are not the leftmost one use an
  unguarded insertion sort, because the previous pivot is a sentinel.

## 3. Optional radix path

`sort_radix` (C++), `sort_i32_radix` (Rust), `SortInt32Radix` (Go) and
`PrefixPivotSortRadix` (Pascal) are for integers of up to 32 bits. If the run
scan finds no structure and 256 neighbour pairs spread over the array look
random (about half descents, almost no equal pairs), an LSD radix sort with
n extra elements is used; otherwise the normal algorithm.

## 4. Safety

- C++: indices are `std::ptrdiff_t`, elements are moved (not copied), and the
  merge buffer does not need a default constructor. A comparison on doubles
  with NaN values does not crash, but the order is unspecified.
- Rust: every place that holds an element outside the slice has a drop guard,
  so a panicking comparison leaves every element in the slice exactly once.
  All loops are bounded, so an inconsistent comparison cannot read out of
  bounds. The unsafe code is tested with Miri.
- Go: all loops are bounded; an inconsistent comparison gives an unspecified
  order but never a panic or a lost element.

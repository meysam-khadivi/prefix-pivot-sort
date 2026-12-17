# Prefix Pivot Sort

[![CI](https://github.com/meysam-khadivi/prefix-pivot-sort/actions/workflows/ci.yml/badge.svg)](https://github.com/meysam-khadivi/prefix-pivot-sort/actions/workflows/ci.yml)
[![arXiv](https://img.shields.io/badge/arXiv-2612.25605-b31b1b.svg)](https://arxiv.org/abs/2612.25605)
[![crates.io](https://img.shields.io/crates/v/prefix-pivot-sort.svg)](https://crates.io/crates/prefix-pivot-sort)
[![Go Reference](https://pkg.go.dev/badge/github.com/meysam-khadivi/prefix-pivot-sort/go.svg)](https://pkg.go.dev/github.com/meysam-khadivi/prefix-pivot-sort/go)

Prefix Pivot Sort is an adaptive, in-place, unstable comparison sort. It grew out of
a small quick sort idea from 2007: **use the sorted prefix of the array as the
pivot source** and remember where that prefix ends (the *header*), so the
recursion never scans it again. The final version keeps that idea at its core
and adds run detection with galloping merges (from Timsort) and the branchless
partitioning techniques of pdqsort and ipnsort.

**Paper:** M. Khadiviboroujeni, *Prefix Pivot Sort: Quicksort with a Sorted-Prefix Pivot, from a 2007 Student Idea to an Adaptive General-Purpose Sort*, arXiv:2612.25605 [cs.DS], 2026.
<https://arxiv.org/abs/2612.25605>

The same algorithm is available in four languages:

| Language | Location | API |
|---|---|---|
| C++17 (header only) | [`cpp/prefix_pivot_sort.hpp`](cpp/prefix_pivot_sort.hpp) | `prefix_pivot::sort(first, last [, less])`, `prefix_pivot::sort_radix(first, last)` |
| Rust (crate `prefix-pivot-sort`) | [`rust/`](rust) | `sort`, `sort_by`, `sort_by_key`, `sort_by_less`, `sort_i32_radix` |
| Go (module) | [`go/`](go) | `Sort`, `SortFunc`, `SortCmp`, `SortInt32Radix` |
| Pascal (Delphi / Free Pascal) | [`pascal/`](pascal) | `PrefixPivotSort`, `PrefixPivotSortRadix` |

## Quick start

**C++** – copy `cpp/prefix_pivot_sort.hpp` into your project:

```cpp
#include "prefix_pivot_sort.hpp"
std::vector<int> v = {5, 1, 4, 2, 3};
prefix_pivot::sort(v.begin(), v.end());                      // like std::sort
prefix_pivot::sort(v.begin(), v.end(), std::greater<int>()); // with a comparison
```

**Rust**

```toml
[dependencies]
prefix-pivot-sort = "1"
```

```rust
let mut v = vec![5, 1, 4, 2, 3];
prefix_pivot_sort::sort(&mut v);                // like slice::sort_unstable
prefix_pivot_sort::sort_by_key(&mut v, |x| -x); // like slice::sort_unstable_by_key
```

**Go**

```sh
go get github.com/meysam-khadivi/prefix-pivot-sort/go
```

```go
import prefixpivot "github.com/meysam-khadivi/prefix-pivot-sort/go"

x := []int{5, 1, 4, 2, 3}
prefixpivot.Sort(x)                                           // like slices.Sort
prefixpivot.SortFunc(x, func(a, b int) bool { return a > b }) // "less" function
prefixpivot.SortCmp(x, cmp.Compare[int])                      // like slices.SortFunc
```

**Pascal** – add `pascal/PrefixPivotSortUnit.pas` to your project and call
`PrefixPivotSort(list)`. The element type is `TItem` (default `Integer`).

## How it works

1. **Run scan.** Natural ascending runs and descending runs (equal keys
   allowed) are found; descending runs are reversed. If runs cover most of the
   array, the unsorted pieces are quick sorted and all runs are merged with
   galloping merges. On random data the scan gives up after about n/4
   elements, so it costs little.
2. **Quick sort core.**
   - *Sorted prefix (the original 2007 idea):* if the range starts with a
     sorted run, its last element becomes the pivot and only the rest of the
     range is partitioned. The prefix also acts as a sentinel, and the
     *header* index tells the left recursion where the sorted part ends.
   - *Sorted suffix:* the mirror image of the prefix rule.
   - Otherwise a ninther pivot (median of three medians of three).
   - Branchless partitions: block partition (BlockQuicksort / pdqsort), and a
     Lomuto partition with a cyclic permutation (ipnsort) for small,
     trivially copyable types in cache-sized ranges.
   - Equal keys: when the pivot equals the element before the range, all keys
     equal to it are split off in one pass.
   - Small ranges: sorting networks plus insertion sort.
   - Pattern breaking and a heap sort fallback after too many bad splits, so
     the worst case is O(n log n).

Extra memory: none for random data; at most n/2 elements for merges.
The comparison must be a strict weak ordering (as for `std::sort`). In Rust and
Go a wrong comparison or a panicking comparison never corrupts memory or loses
elements; the order is then unspecified. More detail: [docs/algorithm.md](docs/algorithm.md) and the
[paper on arXiv](https://arxiv.org/abs/2612.25605).

## Performance

Each number below is the geometric mean of *time of the standard library sort
/ time of Prefix Pivot Sort* over element types (int32, double, a 32-byte struct,
strings) and sizes (1,000 to 1,000,000). Above 1 means Prefix Pivot Sort is faster.
"Structured" means the 10 non-random patterns listed in
[benchmark/patterns.txt](benchmark/patterns.txt) (sorted, reversed, nearly
sorted, few distinct keys, up-then-down, sorted with a random tail, and so on).

| Language | compared with | random data | structured data | all |
|---|---|---:|---:|---:|
| C++ (g++ 13.3) | pdqsort | 1.22x | 2.83x | 2.62x |
| C++ (clang++ 18.1) | pdqsort | 1.44x | 3.12x | 2.91x |
| Rust 1.97 | `sort_unstable` (ipnsort) | **0.82x** | 3.03x | 2.69x |
| Go 1.24 | `slices.Sort` (pdqsort) | 1.76x | 2.46x | 2.39x |
| Pascal (FPC 3.2.2) | `TArrayHelper.Sort` | 2.62x | 16.29x | 13.65x |

int32, n = 1,000,000, nanoseconds per element (Prefix Pivot Sort / standard library sort, lower is better):

| pattern | C++ (g++) | C++ (clang++) | Rust | Go |
|---|---:|---:|---:|---:|
| random | 23.56 / 23.78 | 18.87 / 24.58 | 20.25 / 16.05 | 32.08 / 71.25 |
| sorted | 0.63 / 0.86 | 0.33 / 0.92 | 0.37 / 0.29 | 0.94 / 0.87 |
| reversed | 0.92 / 2.04 | 0.78 / 1.53 | 0.47 / 0.38 | 1.62 / 1.07 |
| nearly sorted (1%) | 11.37 / 12.03 | 6.78 / 8.67 | 7.96 / 14.37 | 10.43 / 14.15 |
| few distinct (4) | 2.75 / 3.64 | 3.00 / 2.62 | 2.08 / 1.96 | 3.77 / 8.20 |
| up-then-down | 1.75 / 25.55 | 1.46 / 25.89 | 1.80 / 16.47 | 3.78 / 21.38 |
| sorted + random tail | 3.24 / 19.27 | 3.40 / 21.29 | 3.36 / 17.64 | 5.29 / 45.55 |
| sorted, big first | 0.51 / 6.71 | 0.60 / 7.23 | 1.00 / 12.96 | 1.04 / 2.16 |
| 3 runs (up/down/up) | 1.16 / 17.08 | 1.47 / 18.64 | 1.95 / 16.63 | 2.98 / 16.57 |
| random head + sorted | 4.81 / 20.98 | 4.86 / 23.93 | 5.40 / 14.66 | 6.79 / 38.24 |
| reversed, equal keys | 0.70 / 1.43 | 1.19 / 1.82 | 0.72 / 13.04 | 1.52 / 2.96 |

**Please read these numbers with care:**

- All measurements come from **one machine**: a 4-core cloud VM (Intel Xeon
  2.3 GHz, Linux, `-O2 -march=native` / `target-cpu=native`). The VM is noisy;
  differences under about 10% are not meaningful. Results on other CPUs
  (AMD, ARM, Apple silicon) have not been measured yet, and help is welcome.
- **Rust: on random numbers Prefix Pivot Sort is slower** than the standard
  library's `sort_unstable` (about 0.8x). It is roughly equal on structs and
  wins on structured data.
- In C++ the Lomuto partition is only enabled with clang, because it was
  slower with g++ (switch: `PPS_LOMUTO`).
- The Go standard library sort has no branchless block partition, which
  explains most of the gain on random data in Go.
- The Pascal library sort used for comparison is quadratic on some patterns,
  which inflates the Pascal "structured" figure.

Raw data: [benchmark/results/](benchmark/results). To reproduce:
`benchmark/run_all.sh` (needs g++, clang++, cargo, go, fpc and python3;
takes about an hour). `python3 benchmark/summary.py` prints the tables above.

## Correctness

- Randomized tests in every language compare the result with a reference
  sort over 16 input patterns (C++, Rust and Go also test strings, structs,
  move-only types, NaN values, panicking and inconsistent comparisons).
- The Rust unsafe code is checked with Miri (`cargo +nightly miri test --test miri`).
- The C++ tests run under AddressSanitizer and UBSan in CI; the Pascal tests
  run with range and overflow checks.
- [tools/](tools) contains McIlroy's "killer adversary" for quicksort, a
  partial adversary and a hill-climbing worst-case search. Against McIlroy's
  adversary Prefix Pivot Sort needs 0.05–0.10 · n log2 n comparisons, pdqsort about
  2 · n log2 n.

## Limitations

- **Not stable**: equal keys may change their order.
- The speed-ups come mostly from inputs that already have some order. On
  random data the gain depends on the language and compiler (see above).
- Not yet measured outside one x86-64 VM.

## History

The core idea was written in Delphi in September 2007 as a modified quick sort
(the original code is kept unchanged in [history/2007/](history/2007)). In
December 2026 it was developed further, step by step, into the final version
here. See [HISTORY.md](HISTORY.md) for the story and the intermediate versions,
and the [paper](https://arxiv.org/abs/2612.25605) for the full description and measurements.

## Citation

If you use Prefix Pivot Sort in academic work, please cite the paper:

```bibtex
@misc{khadiviboroujeni2026prefixpivotsort,
  title         = {Prefix Pivot Sort: Quicksort with a Sorted-Prefix Pivot,
                   from a 2007 Student Idea to an Adaptive General-Purpose Sort},
  author        = {Khadiviboroujeni, Meysam},
  year          = {2026},
  eprint        = {2612.25605},
  archivePrefix = {arXiv},
  primaryClass  = {cs.DS},
  url           = {https://arxiv.org/abs/2612.25605}
}
```

GitHub's "Cite this repository" button uses [CITATION.cff](CITATION.cff).

## Author

Meysam Khadivi Boroujeni, independent researcher
(meysam.khadivi@yahoo.com, khadivi.me@gmail.com).

The original idea and the 2007 code are by the author. The versions from 2026
were developed together with Claude, an AI assistant made by Anthropic; see
[HISTORY.md](HISTORY.md).

## Related work and credits

Each building block has a known ancestor; the contribution of Prefix Pivot Sort is
the combination around the sorted-prefix pivot and the header hint.

- Sorted prefix as a pivot source is related to Chen's *Proportion Extend Sort*
  (2001), which uses the median of a sorted prefix; sentinels in quick sort go
  back to Sedgewick (1978).
- Block partition: Edelkamp & Weiss, *BlockQuicksort* (2016), and Orson
  Peters' *pdqsort* (zlib licence).
- Lomuto cyclic partition and sorting networks: Rust's *ipnsort* by Lukas
  Bergdoll and Orson Peters (MIT / Apache-2.0).
- Run detection and galloping merge: Tim Peters' *Timsort*.

## Repository layout

```
cpp/         C++17 header + randomized test
rust/        Rust crate (tests, Miri test, stress test and benchmark in examples/)
go/          Go module (code is written once in template.go.txt; gen.sh makes the two copies)
pascal/      Pascal unit (Delphi and Free Pascal) + test program
benchmark/   benchmark programs for all languages, raw results, summary script
tools/       adversary and worst-case search programs
history/     the original 2007 Delphi code
docs/        algorithm description
```

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. The benchmark folder contains third-party code under its own
licence: `pdqsort.h` (zlib) and `timsort.hpp` (MIT).

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this work shall be dual licensed as above, without any
additional terms or conditions.

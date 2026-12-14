# History of Prefix Pivot Sort

## 2007: the original idea

Prefix Pivot Sort started in September 2007 as a modified quick sort written in
Delphi by Meysam Khadivi Boroujeni. The source file in
[history/2007/](history/2007) is kept unchanged (its file timestamp is from
30 September 2007): [`original_2007.pas`](history/2007/original_2007.pas),
the clean version of the algorithm. It still uses the algorithm's working name
from 2007, *Apadana*; the name Prefix Pivot Sort was chosen for the public
release in 2026. The algorithm was tested in a small Delphi program that
compared it with a classic quick sort and counted swaps and comparisons.

The idea, in the words of the code:

```pascal
procedure Apadana(var list: array of integer; const min: integer; const max: integer; const header: integer);
...
  if (header < min) then p := min else p := header;
  while (p < max) and (list[p] <= list[p + 1]) do inc(p);   // skip the sorted prefix
  if (p < max) then
  begin
    i := p; j := max + 1; num := list[i];                     // pivot = last element of the prefix
    ...                                                       // partition only the rest
    if (min < j - 1) then Apadana(list, min, j - 1, p - 1);   // header: the left part starts sorted up to p - 1
    if (j + 1 < max) then Apadana(list, j + 1, max, j + 1);
  end;
```

1. Scan the sorted (ascending) prefix of the range.
2. Use its last element as the pivot. Everything in the prefix is already
   smaller or equal, so only the rest of the range has to be partitioned, and
   the prefix serves as a sentinel for the inner loop.
3. Pass a *header* index to the left recursion: the left part still begins
   with a sorted run that ends at `p - 1`, so it does not have to be scanned
   again.

On sorted and nearly sorted input this runs in O(n). On random input it
behaves like a first-element quick sort, and like every simple quick sort it is
O(n²) on some inputs (reversed, up-then-down).

## 2026: from the idea to a complete sort

In December 2026 the 2007 code was reviewed and developed further in a series
of versions, with the help of an AI coding assistant (Claude). Every version
was tested with randomized tests and benchmarked against the standard sorts
of each language.

| Version | Main changes | Result |
|---|---|---|
| 2 | prefix pivot only when the prefix is at least n/4; descending ranges reversed; ninther pivot; insertion sort for small ranges; heap sort fallback | O(n log n) worst case; about as fast as branchy pdqsort |
| 3 | branchless block partition; equal-key partition; pattern breaking | about 2x faster on random data |
| 4 | Timsort-style run scan with galloping merges; sorted-suffix pivot | about 10x faster on up-then-down, multi-run and "sorted + tail" inputs |
| 5 | profiling-driven partition rewrite; optional radix path for 32-bit integers | C++ equal to pdqsort on random integers |
| final | non-strict descending runs; 4-sample check for the prefix/suffix pivot; Lomuto cyclic partition and sorting networks; panic and comparator safety in Rust and Go; 64-bit safe index arithmetic | the version in this repository |

Problems found and fixed in the final review of version 5:

- descending runs with equal keys (such as `9 9 8 8 7 7`) were not detected,
  which made that input about 6.7x slower than pdqsort;
- C++: index arithmetic in `long` could overflow on Windows (LLP64) for
  n > 8.4 million;
- C++: elements were copied instead of moved, and the merge buffer required a
  default constructor;
- Rust: a panicking comparison could cause a double free;
- Go and Rust: a comparison that is not a strict weak ordering could make an
  unguarded loop run out of bounds.

## Prior art

A search for related work found that every single ingredient is known: the
check for sorted input (pdqsort, ipnsort), a pivot derived from a sorted
prefix (Chen's Proportion Extend Sort, 2001, which uses the prefix *median*),
and sentinels (Sedgewick, 1978). The exact combination of the 2007 version,
the *maximum* of the natural ascending prefix as the pivot together with the
header hint for the recursion, was not found in the literature. It is a
practical engineering idea, not a new complexity result.

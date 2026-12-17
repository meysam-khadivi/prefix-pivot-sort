# prefixpivot (Go)

Prefix Pivot Sort for Go: an adaptive, in-place, unstable sort. A quick sort that
takes its pivot from the sorted prefix of the range (the original 2007 idea),
combined with Timsort-style run detection and galloping merges, and a
branchless block partition. Worst case O(n log n).

```sh
go get github.com/meysam-khadivi/prefix-pivot-sort/go
```

```go
import prefixpivot "github.com/meysam-khadivi/prefix-pivot-sort/go"

prefixpivot.Sort(x)                    // like slices.Sort (cmp.Ordered types)
prefixpivot.SortFunc(x, less)          // less func(a, b E) bool
prefixpivot.SortCmp(x, cmp.Compare[T]) // like slices.SortFunc
prefixpivot.SortInt32Radix(x)          // []int32, radix sort for random-looking data
```

In our benchmark (one x86-64 machine, Go 1.24) it was about 1.8x faster than
`slices.Sort` on random data and about 2.5x faster on partly sorted data.
A comparison function that is not a strict weak ordering gives an unspecified
order, but never a panic and never a lost element. Not stable.

The code is written once in `template.go.txt`; `gen.sh` generates
`sort_ordered.go` and `sort_func.go` (do not edit those by hand).

Tests: `go test -run . -tests=300000`.

Paper: [arXiv:2612.25605](https://arxiv.org/abs/2612.25605) (*Prefix Pivot Sort: Quicksort with a Sorted-Prefix Pivot, from a 2007 Student Idea to an Adaptive General-Purpose Sort*).

More information and benchmarks for all languages:
<https://github.com/meysam-khadivi/prefix-pivot-sort>.

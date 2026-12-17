// Package prefixpivot is the Go version of Prefix Pivot Sort.
//
// Meysam's quick sort from 2007 (pivot = end of the sorted prefix, the
// "header" hint) grown into a complete adaptive sort, the same algorithm as
// the final C++ and Rust versions:
//
//  1. Run scan (from Timsort): natural ascending runs and descending runs
//     (also with equal keys) are found; descending ones are reversed. If the
//     runs cover most of the array, the unsorted pieces are quick sorted and
//     everything is merged with galloping merges. On random data the scan
//     gives up after about n/4 elements.
//  2. Quick sort core: sorted prefix pivot (the 2007 idea), sorted suffix
//     pivot, ninther, branchless partitions (block partition; Lomuto with a
//     cyclic permutation for small element types), equal-key partition,
//     pattern breaking and a heap sort fallback (worst case O(n log n)).
//
// Not stable. Extra memory: none for random data, at most n/2 elements for
// merges. A comparison function that is not a strict weak ordering gives an
// unspecified order but never a panic and never a lost element.
//
// Paper: M. Khadiviboroujeni, "Prefix Pivot Sort: Quicksort with a Sorted-Prefix Pivot, from a 2007 Student Idea to an Adaptive General-Purpose Sort",
// arXiv:2612.25605 (2026), https://arxiv.org/abs/2612.25605
//
// The code is written once in template.go.txt; gen.sh makes the two copies.
package prefixpivot

import (
	"cmp"
	"unsafe"
)

const (
	minRun     = 32
	maxBlocks  = 256
	minGallop  = 7
	useLomuto  = true // Lomuto partition for random looking ranges of small types
	smallBytes = 8    // "small" element type: at most this many bytes
)

func b2i(b bool) int {
	if b {
		return 1
	}
	return 0
}

// Lomuto writes every element: only for ranges that fit in the cache
// (bigger ranges were 1.3-1.4x slower with few distinct keys)
const lomutoMaxBytes = 2 << 20

func fitsCache[T any](n int) bool {
	var z T
	return n*int(unsafe.Sizeof(z)) <= lomutoMaxBytes
}

// Lomuto is used only by Sort (numbers): through a function value (SortFunc)
// it was slower than the block partition in every measurement.
func isSmall[E any]() bool {
	var z E
	return unsafe.Sizeof(z) <= smallBytes
}

// Sort sorts x in ascending order (like slices.Sort; NaNs come first).
func Sort[S ~[]E, E cmp.Ordered](x S) { sortSliceO([]E(x), isSmall[E]()) }

// SortFunc sorts x with a "less than" function. slices.SortFunc takes a
// three-way function instead; use SortCmp for that.
func SortFunc[S ~[]E, E any](x S, less func(a, b E) bool) { sortSliceF([]E(x), false, less) }

// SortCmp sorts x with a three-way comparison function, like slices.SortFunc.
func SortCmp[S ~[]E, E any](x S, c func(a, b E) int) {
	sortSliceF([]E(x), false, func(a, b E) bool { return c(a, b) < 0 })
}

// SortInt32Radix is Sort with an extra path for int32: large arrays that
// look random (and have no long runs) are sorted with an LSD radix sort
// (needs n extra elements).
func SortInt32Radix(l []int32) {
	n := len(l)
	if n < 2 {
		return
	}
	if n < 2*minRun {
		sortRangeO(l, 0, n-1, 0, true)
		return
	}
	ok, firstEnd := runsO(l, true)
	if ok {
		return
	}
	if n >= 2048 && firstEnd < n/4 && looksRandom(l) {
		radixInt32(l)
	} else {
		sortRangeO(l, 0, n-1, firstEnd, true)
	}
}

// 256 neighbour pairs spread over the array: random data has ~50% descents
// and almost no equal pairs (radix sort loses on sorted-ish data and on few
// distinct values)
func looksRandom(l []int32) bool {
	n := len(l)
	desc, eq := 0, 0
	for k := 0; k < 256; k++ {
		i := k * (n - 2) / 255
		desc += b2i(l[i+1] < l[i])
		eq += b2i(l[i+1] == l[i])
	}
	return desc >= 96 && eq <= 8
}

func radixInt32(a []int32) {
	n := len(a)
	tmp := make([]int32, n)
	src, dst := a, tmp
	for sh := uint(0); sh < 32; sh += 8 {
		var cnt [256]int
		for _, x := range src {
			cnt[(uint32(x)^0x80000000)>>sh&255]++
		}
		if cnt[(uint32(src[0])^0x80000000)>>sh&255] == n { // all the same digit
			continue
		}
		s := 0
		for d := range cnt {
			c := cnt[d]
			cnt[d] = s
			s += c
		}
		for _, x := range src {
			k := (uint32(x) ^ 0x80000000) >> sh & 255
			dst[cnt[k]] = x
			cnt[k]++
		}
		src, dst = dst, src
	}
	if &src[0] != &a[0] {
		copy(a, src)
	}
}

// "<=" for the equal-key partition of the ordered version
func leO[T cmp.Ordered](a, b T) bool { return !cmp.Less(b, a) }

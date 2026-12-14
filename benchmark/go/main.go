// Final benchmark, Go part. Same data and method as bench.cpp (C++):
// pools of distinct inputs, algorithms interleaved, best of 5 rounds.
// Run: go run . results_go.csv
package main

import (
	prefixpivot "github.com/meysam-khadivi/prefix-pivot-sort/go"
	"cmp"
	"fmt"
	"os"
	"slices"
	"time"
)

type sm struct{ s uint64 }

func (r *sm) next() uint64 {
	r.s += 0x9E3779B97F4A7C15
	z := r.s
	z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
	z = (z ^ (z >> 27)) * 0x94D049BB133111EB
	return z ^ (z >> 31)
}

var PAT = []string{"random", "sorted", "reversed", "nearly sorted (1%)", "few distinct (4)", "up-then-down",
	"sorted + random tail", "sorted, big first", "3 runs (up/down/up)", "random head + sorted", "reversed, equal keys"}

func pattern(k int, n, copyNo int64) []int64 {
	r := &sm{uint64(1000 + int64(k) + 1000003*copyNo)}
	a := make([]int64, n)
	for i := int64(0); i < n; i++ {
		switch k {
		case 0:
			a[i] = int64(r.next() % 2000000000)
		case 1, 3, 6:
			a[i] = i
		case 2:
			a[i] = n - i
		case 4:
			a[i] = int64(r.next() % 4)
		case 5:
			if i < n/2 {
				a[i] = i
			} else {
				a[i] = n - i
			}
		case 7:
			a[i] = i + 1
		case 8:
			if i < n/3 {
				a[i] = i
			} else if i < 2*(n/3) {
				a[i] = n - i
			} else {
				a[i] = i - n/2
			}
		case 9:
			if i < n/10 {
				a[i] = int64(r.next() % uint64(n))
			} else {
				a[i] = i
			}
		default:
			a[i] = (n - i) / 4
		}
	}
	if k == 3 {
		for t := int64(0); t < n/100+1; t++ {
			x := r.next() % uint64(n)
			y := r.next() % uint64(n)
			a[x], a[y] = a[y], a[x]
		}
	}
	if k == 6 {
		for i := n - n/20; i < n; i++ {
			a[i] = int64(r.next() % uint64(n))
		}
	}
	if k == 7 {
		a[0] = n + 5
	}
	return a
}

type algo[T any] struct {
	name string
	f    func([]T)
}

type Rec struct {
	Key     int32
	Payload [28]byte
}

var out *os.File

func runType[T any](tname string, sizes []int64, perRound int64, mk func(int64) T, keyLess func(a, b T) bool, algos []algo[T]) {
	for _, n := range sizes {
		for k := range PAT {
			pool := max(1, min(64, perRound/n))
			reps := max(1, perRound/(n*pool))
			src := make([][]T, pool)
			work := make([][]T, pool)
			for p := range src {
				pv := pattern(k, n, int64(p))
				src[p] = make([]T, n)
				work[p] = make([]T, n)
				for i, v := range pv {
					src[p][i] = mk(v)
				}
			}
			ref := slices.Clone(src[0])
			slices.SortFunc(ref, func(a, b T) int {
				if keyLess(a, b) {
					return -1
				}
				if keyLess(b, a) {
					return 1
				}
				return 0
			})
			for _, al := range algos {
				w := slices.Clone(src[0])
				al.f(w)
				for i := range w {
					if keyLess(w[i], ref[i]) || keyLess(ref[i], w[i]) {
						fmt.Fprintln(os.Stderr, "WRONG", al.name, tname, n, PAT[k])
						break
					}
				}
			}
			best := make([]float64, len(algos))
			for i := range best {
				best[i] = 1e300
			}
			for round := 0; round < 5; round++ {
				for a, al := range algos {
					var tot time.Duration
					for rep := int64(0); rep < reps; rep++ {
						for p := range work {
							copy(work[p], src[p])
						}
						t0 := time.Now()
						for p := range work {
							al.f(work[p])
						}
						tot += time.Since(t0)
					}
					best[a] = min(best[a], float64(tot.Nanoseconds())/float64(reps*pool*n))
				}
			}
			for a, al := range algos {
				fmt.Fprintf(out, "Go,go,%s,%d,\"%s\",%s,%.3f\n", tname, n, PAT[k], al.name, best[a])
			}
			out.Sync()
			fmt.Fprintf(os.Stderr, "go %s n=%d %s done\n", tname, n, PAT[k])
		}
	}
}

func ordered[T cmp.Ordered]() []algo[T] {
	return []algo[T]{
		{"Prefix Pivot Sort", func(x []T) { prefixpivot.Sort(x) }},
		{"slices.Sort (pdqsort)", func(x []T) { slices.Sort(x) }},
		{"slices.SortStableFunc", func(x []T) { slices.SortStableFunc(x, cmp.Compare[T]) }},
	}
}

func main() {
	path := "results_go.csv"
	if len(os.Args) > 1 {
		path = os.Args[1]
	}
	var err error
	out, err = os.Create(path)
	if err != nil {
		panic(err)
	}
	fmt.Fprintln(out, "lang,compiler,type,n,pattern,algo,ns_per_element")
	S := []int64{1000, 100000, 1000000}
	a32 := ordered[int32]()
	a32 = slices.Insert(a32, 1, algo[int32]{"Prefix Pivot Sort + radix", prefixpivot.SortInt32Radix})
	runType("int32", S, 2000000, func(v int64) int32 { return int32(v) }, func(a, b int32) bool { return a < b }, a32)
	runType("double", S, 2000000, func(v int64) float64 { return float64(v)*0.5 + 0.25 }, func(a, b float64) bool { return a < b }, ordered[float64]())
	rl := func(a, b Rec) bool { return a.Key < b.Key }
	rc := func(a, b Rec) int { return cmp.Compare(a.Key, b.Key) }
	runType("struct (32 bytes)", S, 2000000, func(v int64) Rec {
		r := Rec{Key: int32(v)}
		for i := range r.Payload {
			r.Payload[i] = byte(v & 0x7f)
		}
		return r
	}, rl, []algo[Rec]{
		{"Prefix Pivot Sort", func(x []Rec) { prefixpivot.SortFunc(x, rl) }},
		{"slices.Sort (pdqsort)", func(x []Rec) { slices.SortFunc(x, rc) }},
		{"slices.SortStableFunc", func(x []Rec) { slices.SortStableFunc(x, rc) }},
	})
	runType("string", []int64{1000, 100000}, 600000, func(v int64) string { return fmt.Sprintf("item_%010d", v) }, func(a, b string) bool { return a < b }, ordered[string]())
}

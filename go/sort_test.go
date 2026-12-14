package prefixpivot

// Randomized correctness tests. Every result is compared with slices.Sort.
//   go test -run . -tests=300000 -seed=2

import (
	"cmp"
	"flag"
	"fmt"
	"math"
	"math/rand"
	"slices"
	"testing"
)

var nTests = flag.Int("tests", 100000, "number of random arrays")
var seed = flag.Int64("seed", 1, "random seed")

// the same 16 patterns as the C++ and Rust tests
func makeArray(r *rand.Rand, tt int) []int32 {
	u := func() int { return int(r.Uint32() >> 1) }
	lim := 100000
	if tt%10 != 0 {
		lim = 300
	} else if tt%100 != 0 {
		lim = 5000
	}
	n := 1 + u()%lim
	m := 1 + u()%100000
	if tt%3 == 0 {
		m = 1 + u()%(1+tt%7)
	}
	pat := tt % 16
	runs := 1 + u()%20
	rl := n/runs + 1
	a := make([]int32, n)
	for i := 0; i < n; i++ {
		var v int
		switch pat {
		case 0:
			v = u() % m
		case 1:
			v = i
		case 2:
			v = n - i
		case 3:
			if i < n/2 {
				v = i
			} else {
				v = n - i
			}
		case 4:
			v = (i % 17) * (u() % 3)
		case 5:
			v = i
			if u()%10 == 0 {
				v += u() % 50
			}
		case 6:
			if (i/rl)%2 == 1 {
				v = rl - i%rl
			} else {
				v = i % rl
			}
			if m <= 10 {
				v = 0
			}
			if m < 5 {
				v += u() % 2
			}
		case 7:
			v = i % rl
		case 8:
			v = i
			if i >= n-n/20 {
				v = u() % n
			}
		case 9:
			v = i
			if i < n/10 {
				v = u() % n
			}
		case 10:
			v = i
			if (i/rl)%3 == 1 {
				v = u() % m
			}
		case 12: // descending with equal keys
			v = (n - i) / (1 + tt%5)
		case 13: // sorted prefix spanning the range
			v = u() % (3 * n)
			if i < n/3 {
				v = i * 3
			}
		case 14: // random + sorted suffix
			v = u() % n
			if i > n-n/3 {
				v = i
			}
		case 15: // up/down runs with equal keys
			if (i/rl)%2 == 1 {
				v = (rl - i%rl) / 2
			} else {
				v = (i % rl) / 3
			}
		default:
			d := 1
			if i%rl == 0 {
				d = 2
			}
			v = (u() % m) / d
		}
		a[i] = int32(v)
	}
	if pat == 11 && n > 1 {
		slices.Sort(a)
		s := u() % n
		e := s + u()%(n-s)
		if u()%2 == 1 {
			slices.Reverse(a[s:e])
		} else {
			a = append(a[s:], a[:s]...)
		}
	}
	return a
}

func TestRandom(t *testing.T) {
	r := rand.New(rand.NewSource(*seed))
	bad := 0
	fail := func(format string, args ...any) {
		if bad < 10 {
			t.Errorf(format, args...)
		}
		bad++
	}
	for tt := 0; tt < *nTests; tt++ {
		a := makeArray(r, tt)
		n := len(a)
		want := slices.Clone(a)
		slices.Sort(want)
		c := slices.Clone(a)
		Sort(c)
		d := slices.Clone(a)
		SortInt32Radix(d)
		e := slices.Clone(a)
		SortFunc(e, func(x, y int32) bool { return x < y })
		if !slices.Equal(c, want) || !slices.Equal(d, want) || !slices.Equal(e, want) {
			fail("bad int32 pattern %d n %d", tt%16, n)
		}
		if tt%4 == 0 { // int64 reversed order (SortCmp)
			g := make([]int64, n)
			for i, x := range a {
				g[i] = int64(x) << 20
			}
			w := slices.Clone(g)
			slices.SortFunc(w, func(x, y int64) int { return cmp.Compare(y, x) })
			SortCmp(g, func(x, y int64) int { return cmp.Compare(y, x) })
			if !slices.Equal(g, w) {
				fail("bad int64 desc n %d", n)
			}
		}
		if tt%8 == 0 { // float64 with NaN: cmp.Less puts NaNs first
			f := make([]float64, n)
			for i, x := range a {
				f[i] = float64(x) / 3
				if x%97 == 5 {
					f[i] = math.NaN()
				}
			}
			w := slices.Clone(f)
			slices.Sort(w)
			Sort(f)
			if !slices.EqualFunc(f, w, func(p, q float64) bool { return p == q || (p != p && q != q) }) {
				fail("bad float64 n %d", n)
			}
		}
		if tt%16 == 0 { // strings
			s := make([]string, n)
			for i, x := range a {
				s[i] = fmt.Sprintf("k%08d", x)
			}
			s2 := slices.Clone(s)
			slices.Sort(s2)
			Sort(s)
			if !slices.Equal(s, s2) {
				fail("bad strings n %d", n)
			}
		}
		if tt%6 == 0 { // small and big structs: only the key is compared, the payload must travel with it
			type rec struct{ k, id int32 }
			type big struct {
				k   int32
				id  int32
				pad [6]int64
			}
			v := make([]rec, n)
			b := make([]big, n)
			for i, x := range a {
				v[i] = rec{x, int32(i)}
				b[i] = big{k: x, id: int32(i)}
				b[i].pad[5] = int64(i)
			}
			SortFunc(v, func(p, q rec) bool { return p.k < q.k })
			SortFunc(b, func(p, q big) bool { return p.k < q.k })
			ids := make([]int32, n)
			ids2 := make([]int32, n)
			for i := range v {
				if v[i].k != want[i] || b[i].k != want[i] || b[i].pad[5] != int64(b[i].id) {
					fail("bad struct n %d", n)
					break
				}
				ids[i] = v[i].id
				ids2[i] = b[i].id
			}
			slices.Sort(ids)
			slices.Sort(ids2)
			for i := range ids {
				if ids[i] != int32(i) || ids2[i] != int32(i) {
					fail("bad struct payload n %d", n)
					break
				}
			}
		}
	}
	t.Logf("tests=%d bad=%d", *nTests, bad)
}

// Comparison functions that are not a strict weak ordering: the result is
// unspecified, but there must be no panic and no lost or doubled element.
func TestBadComparisons(t *testing.T) {
	r := rand.New(rand.NewSource(*seed + 7))
	bads := []struct {
		name string
		f    func(x, y int32) bool
	}{
		{"<=", func(x, y int32) bool { return x <= y }},
		{"random", func(x, y int32) bool { return r.Intn(2) == 0 }},
		{"always true", func(x, y int32) bool { return true }},
		{"always false", func(x, y int32) bool { return false }},
		{"not transitive", func(x, y int32) bool { return (x-y)%3 == 1 || (y-x)%3 == 2 }},
	}
	tests := *nTests / 5
	for tt := 0; tt < tests; tt++ {
		a := makeArray(r, tt)
		for i := range a { // unique values: a permutation check is a plain sort
			a[i] = a[i]*int32(len(a)+1) + int32(i)
		}
		for _, bc := range bads {
			c := slices.Clone(a)
			func() {
				defer func() {
					if e := recover(); e != nil {
						t.Fatalf("%s: panic %v (n %d pattern %d)", bc.name, e, len(a), tt%16)
					}
				}()
				SortFunc(c, bc.f)
			}()
			slices.Sort(c)
			w := slices.Clone(a)
			slices.Sort(w)
			if !slices.Equal(c, w) {
				t.Fatalf("%s: elements lost (n %d pattern %d)", bc.name, len(a), tt%16)
			}
		}
	}
	t.Logf("bad comparison tests=%d ok", tests*len(bads))
}

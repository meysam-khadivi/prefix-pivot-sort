package prefixpivot_test

import (
	"cmp"
	"fmt"
	"strings"

	prefixpivot "github.com/meysam-khadivi/prefix-pivot-sort/go"
)

func ExampleSort() {
	x := []int{5, 1, 4, 2, 3}
	prefixpivot.Sort(x)
	fmt.Println(x)
	// Output: [1 2 3 4 5]
}

func ExampleSortFunc() {
	words := []string{"pear", "Fig", "banana"}
	prefixpivot.SortFunc(words, func(a, b string) bool { return strings.ToLower(a) < strings.ToLower(b) })
	fmt.Println(words)
	// Output: [banana Fig pear]
}

func ExampleSortCmp() {
	type person struct {
		name string
		age  int
	}
	people := []person{{"Dara", 41}, {"Sara", 27}, {"Kian", 35}}
	prefixpivot.SortCmp(people, func(a, b person) int { return cmp.Compare(a.age, b.age) })
	fmt.Println(people)
	// Output: [{Sara 27} {Kian 35} {Dara 41}]
}

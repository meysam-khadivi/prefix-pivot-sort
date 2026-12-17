// Prefix Pivot Sort - final version (C++17, header only)
// =====================================================================
// Meysam's quick sort from 2007 (pivot = end of the sorted prefix, the
// "header" hint) grown into a complete adaptive sort:
//
//  1. Run scan (from Timsort): natural ascending runs and descending runs
//     (also with equal keys) are found; descending ones are reversed.
//     If the runs cover most of the array, the unsorted pieces are quick
//     sorted and everything is merged with galloping merges. On random
//     data the scan gives up after about n/4 elements.
//  2. Quick sort core:
//     - sorted prefix ("header", the 2007 idea): pivot = last element of
//       the sorted prefix, only the rest is partitioned;
//     - sorted suffix ("trailer"): the mirror image;
//     - otherwise ninther pivot (median of 3 medians of 3);
//     - branchless partition: Lomuto with a cyclic permutation for small
//       trivially copyable types, block partition (BlockQuicksort) for others;
//     - equal keys: if the pivot equals the element before the range, all
//       keys equal to it are split off in one pass;
//     - small ranges: sorting networks + insertion sort (small types),
//       insertion sort (other types);
//     - pattern breaking and a heap sort fallback after too many bad splits,
//       so the worst case is O(n log n).
//  Not stable. Extra memory: none for random data; for merges a buffer of
//  at most n/2 elements.
//
//  API:  prefix_pivot::sort(first, last [, less])   contiguous ranges (pointers,
//                                              std::vector, std::array ...)
//        prefix_pivot::sort_radix(first, last)      integers of up to 32 bits: random
//                                              looking data goes to an LSD radix
//                                              sort (n extra elements)
//  The comparison must be a strict weak ordering, as for std::sort.
//  (A "<" on doubles with NaN values does not crash, but the order is then
//  unspecified.)
//
//  Credits: block partition after pdqsort (Orson Peters, zlib licence) and
//  BlockQuicksort (Edelkamp & Weiss); Lomuto cyclic partition and the
//  sorting networks after Rust's ipnsort (Lukas Bergdoll & Orson Peters,
//  MIT/Apache-2.0); galloping merge after Timsort (Tim Peters).
//
//  Paper: M. Khadiviboroujeni, arXiv:2612.25605 (2026), https://arxiv.org/abs/2612.25605
#pragma once
#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <functional>
#include <iterator>
#include <memory>
#include <type_traits>
#include <utility>
#include <vector>

// ---- experiment switches (the final values are the defaults) ----
#ifndef PPS_LOMUTO            // Lomuto cyclic partition for small types: measured faster
#if defined(__clang__)       // with clang (1.2-1.4x on random numbers), slower with gcc
#define PPS_LOMUTO 1
#else
#define PPS_LOMUTO 0
#endif
#endif
#ifndef PPS_NETWORK           // sorting-network small sort for small types
#define PPS_NETWORK 1
#endif
#ifndef PPS_LOMUTO_MAX_BYTES  // Lomuto writes every element: only for ranges that fit in the
#define PPS_LOMUTO_MAX_BYTES (2 << 20) // cache (bigger ranges: 1.3-1.4x slower with few distinct keys)
#endif
#ifndef PPS_SMALL_BYTES       // "small type" = trivially copyable and at most this size
#define PPS_SMALL_BYTES 16
#endif

namespace prefix_pivot {
namespace detail {
using idx = std::ptrdiff_t;
constexpr idx MINRUN = 32, MAX_BLOCKS = 256, MIN_GALLOP = 7, BLOCK = 64;

template<class T> struct is_small
  : std::integral_constant<bool, std::is_trivially_copyable<T>::value && sizeof(T) <= PPS_SMALL_BYTES> {};
// the pivot: a copy for small types (stays in a register), a reference for others (no copy)
template<class T> using pivot_t = typename std::conditional<is_small<T>::value, const T, const T&>::type;

// ---------------- small helpers ----------------
// sorts l[a], l[b], l[c]; returns how many swaps were needed (0 = were in order)
template<class T, class C> inline int sort3(T* l, idx a, idx b, idx c, C& lt) {
  int k = 0;
  if (lt(l[b], l[a])) { std::swap(l[a], l[b]); k++; }
  if (lt(l[c], l[b])) { std::swap(l[b], l[c]); k++; }
  if (lt(l[b], l[a])) { std::swap(l[a], l[b]); k++; }
  return k;
}
// insertion sort of l[mn..mx]; l[mn..h] is already sorted
template<class T, class C> void ins_sort(T* l, idx mn, idx mx, idx h, C& lt) {
  for (idx i = (h < mn ? mn : h) + 1; i <= mx; i++) {
    if (!lt(l[i], l[i - 1])) continue;
    T v = std::move(l[i]); idx k = i - 1;
    do { l[k + 1] = std::move(l[k]); k--; } while (k >= mn && lt(v, l[k]));
    l[k + 1] = std::move(v);
  }
}
// same, "unguarded": needs l[mn-1] <= every element of the range (true for
// every range except the leftmost one: l[mn-1] is a pivot)
template<class T, class C> void ins_unguarded(T* l, idx mn, idx mx, idx h, C& lt) {
  for (idx i = (h < mn ? mn : h) + 1; i <= mx; i++) {
    if (!lt(l[i], l[i - 1])) continue;
    T v = std::move(l[i]); idx k = i - 1;
    do { l[k + 1] = std::move(l[k]); k--; } while (lt(v, l[k]));
    l[k + 1] = std::move(v);
  }
}
// insertion sort that gives up after moving 8 elements (pdqsort)
template<class T, class C> bool partial_ins(T* l, idx mn, idx mx, C& lt) {
  idx moved = 0;
  for (idx i = mn + 1; i <= mx; i++) {
    if (!lt(l[i], l[i - 1])) continue;
    T v = std::move(l[i]); idx k = i - 1;
    do { l[k + 1] = std::move(l[k]); k--; } while (k >= mn && lt(v, l[k]));
    l[k + 1] = std::move(v);
    moved += i - 1 - k;
    if (moved > 8) return false;
  }
  return true;
}
template<class T, class C> void heap_sort(T* l, idx mn, idx mx, C& lt) {
  std::make_heap(l + mn, l + mx + 1, lt); std::sort_heap(l + mn, l + mx + 1, lt);
}

// ---------------- sorting networks (small trivially copyable types) ----------------
template<class T, class C> inline void cswap(T* v, int a, int b, C& lt) {
  T* pa = v + a; T* pb = v + b;
  bool s = lt(*pb, *pa);
  // select the addresses without a branch (compilers differ in what they turn into cmov)
#if defined(__clang__)
  const T* lo = s ? pb : pa; const T* hi = s ? pa : pb;
#else
  std::uintptr_t ua = reinterpret_cast<std::uintptr_t>(pa), ub = reinterpret_cast<std::uintptr_t>(pb);
  std::uintptr_t d = (ua ^ ub) & (std::uintptr_t(0) - std::uintptr_t(s));
  const T* lo = reinterpret_cast<const T*>(ua ^ d); const T* hi = reinterpret_cast<const T*>(ub ^ d);
#endif
  T x = *lo, y = *hi; *pa = x; *pb = y;
}
// optimal networks for 9 and 13 inputs (Bert Dobbelaere's list, as in Rust's ipnsort)
static const unsigned char NET9[] = {0,3,1,7,2,5,4,8,0,7,2,4,3,8,5,6,0,2,1,3,4,5,7,8,1,4,3,6,5,7,0,1,2,4,3,5,6,8,2,3,4,5,6,7,1,2,3,4,5,6};
static const unsigned char NET13[] = {0,12,1,10,2,9,3,7,5,11,6,8,1,6,2,3,4,11,7,9,8,10,0,4,1,2,3,6,7,8,9,10,11,12,4,6,5,9,8,11,10,12,0,5,3,8,4,7,6,11,9,10,0,1,2,5,6,9,7,8,10,11,1,3,2,4,5,6,9,10,1,2,3,4,5,7,6,8,2,3,4,5,6,7,8,9,3,4,5,6};
template<class T, class C> void sort_region(T* v, idx len, C& lt) {     // network + insertion sort
  idx pre = 1;
  if (len >= 13) { for (int k = 0; k < 90; k += 2) detail::cswap(v, NET13[k], NET13[k + 1], lt); pre = 13; }
  else if (len >= 9) { for (int k = 0; k < 50; k += 2) detail::cswap(v, NET9[k], NET9[k + 1], lt); pre = 9; }
  detail::ins_sort(v, 0, len - 1, pre - 1, lt);
}
// merge the sorted halves of src[0..len) into dst, from both ends at once
// (bidirectional merge: Igor van den Hoven's quadsort, as in ipnsort).
// All reads stay inside src whatever the comparison returns. Returns false if
// the comparison is inconsistent (e.g. NaN): then dst is not usable.
template<class T, class C> bool bidir_merge(const T* src, idx len, T* dst, C& lt) {
  idx half = len / 2;
  const T *a = src, *b = src + half, *ar = src + half - 1, *br = src + len - 1;
  T *d = dst, *dr = dst + len - 1;
  for (idx k = 0; k < half; k++) {
    bool ta = !lt(*b, *a); std::memcpy(static_cast<void*>(d++), ta ? a : b, sizeof(T)); a += ta; b += !ta;
    bool tr = lt(*br, *ar); std::memcpy(static_cast<void*>(dr--), tr ? ar : br, sizeof(T)); ar -= tr; br -= !tr;
  }
  if (len & 1) { bool ta = a <= ar; std::memcpy(static_cast<void*>(d), ta ? a : b, sizeof(T)); a += ta; b += !ta; }
  return a == ar + 1 && b == br + 1;                 // every element taken exactly once
}
// sorts l[mn..mx], at most 32 elements
template<class T, class C> void small_sort(T* l, idx mn, idx mx, C& lt) {
  T* v = l + mn; idx len = mx - mn + 1;
  if (len < 2) return;
  if (len < 18) { detail::sort_region(v, len, lt); return; }
  idx half = len / 2;
  detail::sort_region(v, half, lt); detail::sort_region(v + half, len - half, lt);
  alignas(T) unsigned char tmp[32 * sizeof(T)];       // raw storage, T needs no default constructor
  if (detail::bidir_merge(v, len, reinterpret_cast<T*>(tmp), lt)) std::memcpy(static_cast<void*>(v), tmp, sizeof(T) * len);
  else detail::ins_sort(v, 0, len - 1, 0, lt);                // inconsistent comparison: v is unchanged, no element lost
}

// ---------------- partitions ----------------
// All partitions: pivot l[s], partition l[s+1..e]; lt(x,pivot) goes left.
// They return the final pivot position; already = nothing had to move.

// branchy Hoare partition (used when the samples say "nearly sorted")
template<class T, class C> idx hoare_part(T* l, idx s, idx e, C& lt, bool& already) {
  pivot_t<T> piv = l[s]; idx i = s, j = e + 1; already = true;
  for (;;) {
    do i++; while (i <= e && lt(l[i], piv));
    do j--; while (lt(piv, l[j]));                    // l[s] stops it
    if (i >= j) break;
    std::swap(l[i], l[j]); already = false;
  }
  if (j != s) std::swap(l[s], l[j]);
  return j;
}
// branchless block partition (BlockQuicksort; the version of pdqsort)
template<class T, class C> idx block_part(T* l, idx s, idx e, C& lt, bool& already) {
  pivot_t<T> piv = l[s]; idx first = s, last = e + 1;
  while (++first <= e && lt(l[first], piv));          // first element >= pivot
  while (--last > first && !lt(l[last], piv));        // last element < pivot
  already = first >= last;
  if (!already) {
    std::swap(l[first], l[last]); first++;            // unknown part = [first .. last)
    unsigned char offL[BLOCK], offR[BLOCK];
    idx baseL = first, baseR = last, nL = 0, nR = 0, sL = 0, sR = 0;
    while (first < last) {
      idx unknown = last - first;
      idx lsplit = nL == 0 ? (nR == 0 ? unknown / 2 : unknown) : 0;
      idx rsplit = nR == 0 ? unknown - lsplit : 0;
      if (lsplit >= BLOCK) {
        for (idx i = 0; i < BLOCK;) {                 // unrolled by hand: compilers keep it branch free
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
          offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++;
        }
      } else for (idx i = 0; i < lsplit;) { offL[nL] = (unsigned char)i++; nL += !lt(l[first], piv); first++; }
      if (rsplit >= BLOCK) {
        for (idx i = 0; i < BLOCK;) {
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
          offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv);
        }
      } else for (idx i = 0; i < rsplit;) { offR[nR] = (unsigned char)++i; nR += lt(l[--last], piv); }
      idx num = nL < nR ? nL : nR;
      if (num) {
        T* L = l + baseL; T* R = l + baseR;
        const unsigned char* oL = offL + sL; const unsigned char* oR = offR + sR;
        if (nL == nR) { for (idx k = 0; k < num; k++) std::swap(L[oL[k]], R[-(idx)oR[k]]); } // keeps descending input O(n)
        else {                                       // cyclic permutation: num+1 moves instead of 3*num
          T tmp = std::move(L[oL[0]]); L[oL[0]] = std::move(R[-(idx)oR[0]]);
          for (idx k = 1; k < num; k++) { R[-(idx)oR[k - 1]] = std::move(L[oL[k]]); L[oL[k]] = std::move(R[-(idx)oR[k]]); }
          R[-(idx)oR[num - 1]] = std::move(tmp);
        }
      }
      nL -= num; nR -= num; sL += num; sR += num;
      if (nL == 0) { sL = 0; baseL = first; }
      if (nR == 0) { sR = 0; baseR = last; }
    }
    if (nL) { while (nL--) std::swap(l[baseL + offL[sL + nL]], l[--last]); first = last; }
    if (nR) { while (nR--) { std::swap(l[baseR - offR[sR + nR]], l[first]); first++; } }
  }
  idx pp = first - 1;
  if (pp != s) std::swap(l[s], l[pp]);
  return pp;
}
// branchless Lomuto partition with a cyclic permutation (Bergdoll & Peters,
// Rust's ipnsort). Every element costs 1 comparison and 2 moves, no branch.
// Only for small trivially copyable types.
template<class T, class C> idx lomuto_part(T* l, idx s, idx e, C& lt, bool& already) {
  const T piv = l[s]; idx first = s, last = e + 1;
  while (++first <= e && lt(l[first], piv));
  while (--last > first && !lt(l[last], piv));
  already = first >= last;
  if (!already) {                                     // Lomuto over l[first..last]
    T* v = l + first; T* end = l + last + 1;
    T gap_value = v[0]; T* gap = v; idx num_lt = 0;
    T* right = v + 1; T* unroll_end = end - 1;     // (right + 1 < end could point past the end)
    while (right < unroll_end) {
      for (int u = 0; u < 2; u++) {
        bool r_lt = lt(*right, piv); T* left = v + num_lt;
        *gap = *left; *left = *right; gap = right; num_lt += r_lt; right++;
      }
    }
    if (right < end) { bool r_lt = lt(*right, piv); T* left = v + num_lt; *gap = *left; *left = *right; gap = right; num_lt += r_lt; }
    { bool r_lt = lt(gap_value, piv); T* left = v + num_lt; *gap = *left; *left = gap_value; num_lt += r_lt; }
    first += num_lt;
  }
  idx pp = first - 1;
  l[s] = l[pp]; l[pp] = piv;
  return pp;
}
// fast = the data looks random: Lomuto for small types (it moves every element,
// so nearly sorted ranges use the block partition, which keeps them nearly sorted)
template<class T, class C> inline idx bl_part(T* l, idx s, idx e, C& lt, bool& already, bool fast) {
  (void)fast;
#if PPS_LOMUTO
  if constexpr (is_small<T>::value) { if (fast && (e - s) * (idx)sizeof(T) <= PPS_LOMUTO_MAX_BYTES) return detail::lomuto_part(l, s, e, lt, already); }
#endif
  return detail::block_part(l, s, e, lt, already);
}
template<class C> struct LeOf {                     // "a <= b" from "a < b"
  C& lt;
  template<class T> bool operator()(const T& a, const T& b) const { return !lt(b, a); }
};

// ---------------- quick sort core ----------------
// Sorts l[mn..mx]. l[mn..h] is known sorted (header), l[t..mx] is known
// sorted (trailer; t > mx = nothing known). leftmost = no pivot before mn.
// mixed = an enclosing range already showed disorder: skip the suffix scan.
template<class T, class C>
void core(T* l, idx mn, idx mx, idx h, idx t, int budget, bool allowPrefix, bool leftmost, bool mixed, C& lt) {
  constexpr idx SMALL = (PPS_NETWORK && is_small<T>::value) ? 32 : 24;
  bool allowSuffix = !mixed;
  for (;;) {
    idx n = mx - mn + 1;
    if (n <= SMALL) {
#if PPS_NETWORK
      if constexpr (is_small<T>::value) {        // sorting network, unless the range is half sorted already
        idx p = h < mn ? mn : h;
        while (p < mx && !lt(l[p + 1], l[p])) p++;
        if (p - mn + 1 < n / 2) { detail::small_sort(l, mn, mx, lt); return; }
        h = p;
      }
#endif
      if (leftmost) detail::ins_sort(l, mn, mx, h, lt); else detail::ins_unguarded(l, mn, mx, h, lt);
      return;
    }
    // 1) the sorted prefix (the 2007 idea)
    idx p = h < mn ? mn : h;
    while (p < mx && !lt(l[p + 1], l[p])) p++;
    if (p == mx) return;
    // 1b) whole range non-increasing (equal keys allowed) -> reverse
    if (!mixed && !lt(l[mn], l[p])) {                 // l[mn..p] all equal
      idx q = p;
      while (q < mx && !lt(l[q], l[q + 1])) q++;
      if (q == mx) { std::reverse(l + mn, l + mx + 1); return; }
    }
    idx j;
    // 2a) prefix pivot (2007 idea): pivot = last element of the sorted prefix,
    //     the prefix itself is not touched again. 4 samples of the rest decide:
    //     none above the pivot -> useless split, skip; samples in order -> the
    //     rest is nearly sorted (branchy partition, few swaps); else branchless.
    if (allowPrefix && (p - mn) >= n / 4) {
      idx r = mx - p, a = p + 1 + r / 8, b = p + 1 + (3 * r) / 8, c = p + 1 + (5 * r) / 8, d = p + 1 + (7 * r) / 8;
      if (lt(l[p], l[a]) || lt(l[p], l[b]) || lt(l[p], l[c]) || lt(l[p], l[d])) {
        if (!lt(l[b], l[a]) && !lt(l[c], l[b]) && !lt(l[d], l[c])) {
          idx i = p; j = mx + 1; pivot_t<T> num = l[p];          // the original 2007 partition
          do { do i++; while (!(i > mx || lt(num, l[i]))); do j--; while (!lt(l[j], num)); if (i < j) std::swap(l[i], l[j]); } while (!(i > j));
          std::swap(l[p], l[j]);
        } else { bool dummy; j = detail::block_part(l, p, mx, lt, dummy); }
        if ((mx - j) < (mx - p) / 8) allowPrefix = false;           // peeled off too little
        if (j - mn < mx - j) { detail::core(l, mn, j - 1, p - 1, mx + 1, budget, allowPrefix, leftmost, mixed, lt); mn = j + 1; h = j + 1; t = mx + 1; leftmost = false; }
        else                 { detail::core(l, j + 1, mx, j + 1, mx + 1, budget, allowPrefix, false, mixed, lt);   mx = j - 1; h = p - 1; t = mx + 1; }
        continue;
      }
    }
    // 2b) sorted suffix ("trailer"): pivot = first (smallest) element of the
    //     suffix, only the part before it is partitioned (same 4 samples test)
    if (allowSuffix) {
      idx q = t <= mx ? t : mx;
      while (q > p + 1 && !lt(l[q], l[q - 1])) q--;
      idx r = q - mn, a = mn + r / 8, b = mn + (3 * r) / 8, c = mn + (5 * r) / 8, d = mn + (7 * r) / 8;
      if ((mx - q + 1) >= n / 4 && (lt(l[a], l[q]) || lt(l[b], l[q]) || lt(l[c], l[q]) || lt(l[d], l[q]))) {
        idx i;
        if (!lt(l[b], l[a]) && !lt(l[c], l[b]) && !lt(l[d], l[c])) {
          i = mn - 1; j = q;
          { pivot_t<T> piv = l[q];
            for (;;) {
              do i++; while (lt(l[i], piv));                // l[q] stops it
              do j--; while (j >= mn && !lt(l[j], piv));
              if (i >= j) break;
              std::swap(l[i], l[j]);
            } }
          if (i < q) std::swap(l[i], l[q]);
        } else {                                            // pivot to the front, partition l[mn+1..q]
          std::swap(l[mn], l[q]); bool dummy; i = detail::block_part(l, mn, q, lt, dummy);
        }
        // now l[mn..i-1] < pivot = l[i] <= l[i+1..q], and l[q+1..mx] is sorted
        if ((i - mn) < (q - mn) / 8) allowSuffix = false;
        idx rmn = i + 1, rt = (i < q ? q + 1 : i + 1);             // right part, sorted from rt on
        if (i - mn < mx - i) {
          detail::core(l, mn, i - 1, mn, i, budget, true, leftmost, mixed, lt);
          if (rt > mx ? rmn > mx : rt <= rmn) return;
          mn = rmn; h = rmn; t = rt; leftmost = false;
        } else {
          if (rmn <= mx && rt > rmn) detail::core(l, rmn, mx, rmn, rt, budget, true, false, mixed, lt);
          mx = i - 1; h = mn; t = mx + 1;
        }
        continue;
      }
    }
    // 2c) ninther / median of 3
    // disorder = swaps needed to sort the samples: 0 = looks sorted (branchy Hoare
    // partition, well predicted), 1-2 = nearly sorted (block partition keeps
    // the order), more = looks random (Lomuto for small types)
    idx m = mn + n / 2; int disorder;
    if (n > 128) { idx s = n / 8;
      disorder = detail::sort3(l, mn, mn + s, mn + 2 * s, lt) + detail::sort3(l, m - s, m, m + s, lt) + detail::sort3(l, mx - 2 * s, mx - s, mx, lt) + detail::sort3(l, mn + s, m, mx - s, lt); }
    else disorder = detail::sort3(l, mn, m, mx, lt) ? 3 : 1;    // 3 samples: never trust "sorted"
    std::swap(l[mn], l[m]);
    if (!leftmost && !lt(l[mn - 1], l[mn])) {          // pivot == previous pivot: many equal keys
      LeOf<C> le{lt}; bool dummy; j = detail::bl_part(l, mn, mx, le, dummy, true);
      mn = j + 1; h = j + 1; t = mx + 1; continue;    // keys equal to the pivot are done
    }
    bool already;
    bool fast = disorder > 2;
#if PPS_LOMUTO
    if constexpr (is_small<T>::value) {
      // Lomuto moves every element and destroys any near-sortedness, which the
      // adaptive parts below would have used. So check the local order too:
      // descents among adjacent pairs spread over the range.
      if (fast) {
        int K = n > 128 ? 16 : 4; idx step = (n - 2) / K; int dn = 0;
        for (int k = 0; k < K; k++) { idx i = mn + k * step; dn += lt(l[i + 1], l[i]); }
        fast = dn >= K / 4;
      }
    }
#endif
    j = disorder == 0 ? detail::hoare_part(l, mn, mx, lt, already) : detail::bl_part(l, mn, mx, lt, already, fast);
    if (disorder > 0) mixed = true;
    idx ln = j - mn, rn = mx - j;
    bool unbalanced = ln < n / 8 || rn < n / 8;
    if (unbalanced) {
      if (--budget <= 0) { detail::heap_sort(l, mn, mx, lt); return; }   // guarantees O(n log n)
      if (ln >= 24) { std::swap(l[mn], l[mn + ln / 4]); std::swap(l[j - 1], l[j - ln / 4]); }
      if (rn >= 24) { std::swap(l[j + 1], l[j + 1 + rn / 4]); std::swap(l[mx], l[mx - rn / 4]); }
      mixed = false;                                   // may be a pattern: look again
    }
    if (already && !unbalanced && detail::partial_ins(l, mn, j - 1, lt) && detail::partial_ins(l, j + 1, mx, lt)) return;
    if (ln < rn) { detail::core(l, mn, j - 1, mn, j, budget, true, leftmost, mixed, lt); mn = j + 1; h = j + 1; t = mx + 1; leftmost = false; }
    else         { detail::core(l, j + 1, mx, j + 1, mx + 1, budget, true, false, mixed, lt); mx = j - 1; h = mn; t = mx + 1; }
    allowPrefix = true; allowSuffix = !mixed;
  }
}
template<class T, class C> void sort_range(T* l, idx mn, idx mx, idx h, C& lt) {
  idx n = mx - mn + 1; if (n < 2) return;
  int b = 1; while ((idx(1) << b) < n) b++;
  detail::core(l, mn, mx, h, mx + 1, b, true, true, false, lt);
}

// ---------------- galloping merge (Timsort) ----------------
// exponential searches on the sorted a[0..len)
template<class T, class C> idx lb_left(const T* a, idx len, const T& key, C& lt) {   // first i: !(a[i] < key)
  idx lo = 0, hi = 1; while (hi <= len && lt(a[hi - 1], key)) { lo = hi; hi <<= 1; } if (hi > len) hi = len;
  while (lo < hi) { idx m = lo + (hi - lo) / 2; if (lt(a[m], key)) lo = m + 1; else hi = m; } return lo;
}
template<class T, class C> idx ub_left(const T* a, idx len, const T& key, C& lt) {   // first i: key < a[i]
  idx lo = 0, hi = 1; while (hi <= len && !lt(key, a[hi - 1])) { lo = hi; hi <<= 1; } if (hi > len) hi = len;
  while (lo < hi) { idx m = lo + (hi - lo) / 2; if (lt(key, a[m])) hi = m; else lo = m + 1; } return lo;
}
template<class T, class C> idx lb_right(const T* a, idx len, const T& key, C& lt) {  // same results, searching from the right
  idx k = 1; while (k <= len && !lt(a[len - k], key)) k <<= 1;
  idx lo = k <= len ? len - k + 1 : 0, hi = len - k / 2;
  while (lo < hi) { idx m = lo + (hi - lo) / 2; if (lt(a[m], key)) lo = m + 1; else hi = m; } return lo;
}
template<class T, class C> idx ub_right(const T* a, idx len, const T& key, C& lt) {
  idx k = 1; while (k <= len && lt(key, a[len - k])) k <<= 1;
  idx lo = k <= len ? len - k + 1 : 0, hi = len - k / 2;
  while (lo < hi) { idx m = lo + (hi - lo) / 2; if (lt(key, a[m])) hi = m; else lo = m + 1; } return lo;
}
// A = l[a..a+na) is moved to buf and merged forward
template<class T, class C> void merge_lo(T* l, idx a, idx na, idx nb, std::vector<T>& buf, C& lt) {
  buf.assign(std::make_move_iterator(l + a), std::make_move_iterator(l + a + na));
  T* B = buf.data();
  idx d = a, pa = 0, pb = a + na, eb = a + na + nb;
  while (pa < na && pb < eb) {
    idx ca = 0, cb = 0;
    for (;;) {                                         // one element at a time
      if (lt(l[pb], B[pa])) { l[d++] = std::move(l[pb++]); ca = 0; if (++cb >= MIN_GALLOP || pb == eb) break; }
      else                  { l[d++] = std::move(B[pa++]); cb = 0; if (++ca >= MIN_GALLOP || pa == na) break; }
    }
    if (pa == na || pb == eb) break;
    for (;;) {                                         // galloping: whole blocks
      idx k = detail::ub_left(B + pa, na - pa, l[pb], lt);
      for (idx q = 0; q < k; q++) l[d++] = std::move(B[pa++]);
      if (pa == na) break;
      idx k2 = detail::lb_left(l + pb, eb - pb, B[pa], lt);
      for (idx q = 0; q < k2; q++) l[d++] = std::move(l[pb++]);
      if (pb == eb) break;
      if (k < MIN_GALLOP && k2 < MIN_GALLOP) break;
    }
  }
  while (pa < na) l[d++] = std::move(B[pa++]);
}
// B = l[a+na..a+na+nb) is moved to buf and merged backward
template<class T, class C> void merge_hi(T* l, idx a, idx na, idx nb, std::vector<T>& buf, C& lt) {
  buf.assign(std::make_move_iterator(l + a + na), std::make_move_iterator(l + a + na + nb));
  T* B = buf.data();
  idx d = a + na + nb - 1, pa = a + na - 1, pb = nb - 1;
  while (pa >= a && pb >= 0) {
    idx ca = 0, cb = 0;
    for (;;) {
      if (lt(B[pb], l[pa])) { l[d--] = std::move(l[pa--]); cb = 0; if (++ca >= MIN_GALLOP || pa < a) break; }
      else                  { l[d--] = std::move(B[pb--]); ca = 0; if (++cb >= MIN_GALLOP || pb < 0) break; }
    }
    if (pa < a || pb < 0) break;
    for (;;) {
      idx k = (pa - a + 1) - detail::ub_right(l + a, pa - a + 1, B[pb], lt);   // A elements > B[pb]
      for (idx q = 0; q < k; q++) l[d--] = std::move(l[pa--]);
      if (pa < a) break;
      idx k2 = (pb + 1) - detail::lb_right(B, pb + 1, l[pa], lt);             // B elements >= l[pa]
      for (idx q = 0; q < k2; q++) l[d--] = std::move(B[pb--]);
      if (pb < 0) break;
      if (k < MIN_GALLOP && k2 < MIN_GALLOP) break;
    }
  }
  while (pb >= 0) l[d--] = std::move(B[pb--]);
}
// merge the sorted l[a..a+na) and l[a+na..a+na+nb)
template<class T, class C> void merge(T* l, idx a, idx na, idx nb, std::vector<T>& buf, C& lt) {
  if (na == 0 || nb == 0) return;
  if (!lt(l[a + na], l[a + na - 1])) return;            // already in order
  idx k = detail::ub_left(l + a, na, l[a + na], lt); a += k; na -= k;      // A elements <= B[0] stay
  nb = detail::lb_right(l + a + na, nb, l[a + na - 1], lt);                // B elements >= A[last] stay
  if (na == 0 || nb == 0) return;
  if (na <= nb) detail::merge_lo(l, a, na, nb, buf, lt); else detail::merge_hi(l, a, na, nb, buf, lt);
}

// ---------------- run scan (Timsort idea) ----------------
// true: everything is sorted now. false: no useful runs, nothing but some
// reversed descending runs changed; firstEnd = end of the first ascending run.
template<class T, class C> bool runs(T* l, idx n, C& lt, idx& firstEnd) {
  idx bs[MAX_BLOCKS + 1]; bool bsorted[MAX_BLOCKS + 1]; idx nb = 0;
  const idx maxb = n / 128 < 4 ? 4 : (n / 128 > MAX_BLOCKS ? MAX_BLOCKS : n / 128);   // many short blocks do not pay
  idx unsortedTotal = 0; firstEnd = 0; bool open = false;
  for (idx i = 0; i < n;) {
    if (i == n - 1) {                                  // a single element is left
      if (!open) { if (nb >= maxb) return false; bs[nb] = i; bsorted[nb] = false; nb++; }
      break;
    }
    idx j = i + 1; bool desc;
    if (lt(l[j], l[i])) { desc = true; j++; while (j < n && !lt(l[j - 1], l[j])) j++; }   // non-increasing
    else {
      desc = false; j++; while (j < n && !lt(l[j], l[j - 1])) j++;                        // non-decreasing
      if (j < n && !lt(l[i], l[j - 1])) { desc = true; while (j < n && !lt(l[j - 1], l[j])) j++; }  // equal keys, then down
    }
    idx len = j - i;
    if (i == 0 && (!desc || len >= MINRUN)) firstEnd = j - 1;
    if (len >= MINRUN) {
      if (nb >= maxb) return false;
      if (desc) std::reverse(l + i, l + j);          // not stable: equal keys may be reversed too
      bs[nb] = i; bsorted[nb] = true; nb++; open = false; i = j; continue;
    }
    if (!open) { if (nb >= maxb) return false; bs[nb] = i; bsorted[nb] = false; nb++; open = true; }
    // inside an unsorted stretch: windows of 16, no branches. A run of
    // >= MINRUN (= 2*16) elements always covers a whole window, which then has
    // no descents (ascending) or no ascents (descending).
    idx w = j;
    for (;;) {
      if (w + 16 > n) { w = n; break; }
      if (unsortedTotal + (w - i) > n / 4) return false;
      int dn = 0, up = 0;
      for (int k = 0; k < 15; k++) { dn += lt(l[w + k + 1], l[w + k]); up += lt(l[w + k], l[w + k + 1]); }
      if (dn == 0) { while (w > j && !lt(l[w], l[w - 1])) w--; break; }
      if (up == 0) { while (w > j && !lt(l[w - 1], l[w])) w--; break; }
      w += 16;
    }
    unsortedTotal += w - i; if (unsortedTotal > n / 4) return false;
    i = w;
  }
  bs[nb] = n;
  if (nb == 1 && bsorted[0]) return true;
  for (idx k = 0; k < nb; k++) if (!bsorted[k]) detail::sort_range(l, bs[k], bs[k + 1] - 1, bs[k], lt);
  std::vector<T> buf;                                // at most n/2 elements
  while (nb > 1) {                                   // merge the neighbouring pair with the smallest size
    idx best = 0, bl = bs[2] - bs[0];
    for (idx k = 1; k < nb - 1; k++) { idx s = bs[k + 2] - bs[k]; if (s < bl) { bl = s; best = k; } }
    detail::merge(l, bs[best], bs[best + 1] - bs[best], bs[best + 2] - bs[best + 1], buf, lt);
    for (idx k = best + 1; k < nb; k++) bs[k] = bs[k + 1];
    nb--;
  }
  return true;
}

template<class T, class C> void sort_ptr(T* l, idx n, C& lt) {
  if (n < 2) return;
  if (n < 2 * MINRUN) { detail::sort_range(l, 0, n - 1, 0, lt); return; }
  idx firstEnd;
  if (!detail::runs(l, n, lt, firstEnd)) detail::sort_range(l, 0, n - 1, firstEnd, lt);
}

// ---------------- optional radix path for integers ----------------
template<class T> void radix_int(T* a, idx n) {
  typedef typename std::make_unsigned<T>::type U;
  const U flip = std::is_signed<T>::value ? (U)((U)1 << (sizeof(U) * 8 - 1)) : 0;
  std::vector<T> tmp(n); T* src = a; T* dst = tmp.data();
  for (unsigned sh = 0; sh < sizeof(U) * 8; sh += 8) {
    idx cnt[256] = {0};
    for (idx i = 0; i < n; i++) cnt[(((U)src[i] ^ flip) >> sh) & 255]++;
    if (cnt[(((U)src[0] ^ flip) >> sh) & 255] == n) continue;     // all the same digit: skip
    idx s = 0; for (int d = 0; d < 256; d++) { idx c = cnt[d]; cnt[d] = s; s += c; }
    for (idx i = 0; i < n; i++) dst[cnt[(((U)src[i] ^ flip) >> sh) & 255]++] = src[i];
    std::swap(src, dst);
  }
  if (src != a) std::copy(src, src + n, a);
}
// 256 neighbour pairs spread over the array: random data has ~50% descents
// and almost no equal pairs (radix sort loses on sorted-ish data and on few
// distinct values)
template<class T> bool looks_random(const T* l, idx n) {
  int desc = 0, eq = 0;
  for (idx k = 0; k < 256; k++) { idx i = k * (n - 2) / 255; desc += l[i + 1] < l[i]; eq += l[i + 1] == l[i]; }
  return desc >= 96 && eq <= 8;
}
} // namespace detail

template<class It, class Compare> void sort(It first, It last, Compare comp) {
#if __cplusplus >= 202002L
  static_assert(std::contiguous_iterator<It>, "prefix_pivot::sort needs contiguous memory");
#endif
  auto n = last - first; if (n < 2) return;
  detail::sort_ptr(std::addressof(*first), (detail::idx)n, comp);
}
template<class It> void sort(It first, It last) { prefix_pivot::sort(first, last, std::less<>()); }

template<class It> void sort_radix(It first, It last) {
  using T = typename std::iterator_traits<It>::value_type;
  static_assert(std::is_integral<T>::value && sizeof(T) <= 4, "sort_radix: integers of up to 32 bits");
  detail::idx n = last - first; if (n < 2) return;
  T* l = std::addressof(*first); std::less<T> lt;
  if (n < 2 * detail::MINRUN) { detail::sort_range(l, 0, n - 1, 0, lt); return; }
  detail::idx firstEnd;
  if (detail::runs(l, n, lt, firstEnd)) return;
  if (n >= 2048 && firstEnd < n / 4 && detail::looks_random(l, n)) detail::radix_int(l, n);
  else detail::sort_range(l, 0, n - 1, firstEnd, lt);
}
} // namespace prefix_pivot

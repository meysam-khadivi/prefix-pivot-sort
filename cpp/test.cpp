// Correctness test for prefix_pivot_sort.hpp: random arrays in many patterns, compared with std::sort.
// Types: int (small path), std::string, a 32-byte struct, a move-only type, a type without
// default constructor, double with NaN (must not crash). Usage: test [seed] [tests]
#include "prefix_pivot_sort.hpp"
#include <cstdio>
#include <cstdlib>
#include <cmath>
#include <memory>
#include <random>
#include <string>
#include <vector>
struct Rec { int key; int id; char pad[24]; };                          // 32 bytes, not "small"
struct NoDef { int k; explicit NoDef(int x) : k(x) {} };                // no default constructor
static std::mt19937 r;
std::vector<int> pattern(long t, int& n) {
  n = 1 + r() % (t % 10 ? 300 : (t % 100 ? 5000 : 100000));
  int m = 1 + r() % (t % 3 ? 100000 : (1 + t % 7)); std::vector<int> a(n);
  int pat = t % 16, runs = 1 + r() % 20, rl = n / runs + 1;
  for (int i = 0; i < n; i++) switch (pat) {
    case 0: a[i] = r() % m; break; case 1: a[i] = i; break; case 2: a[i] = n - i; break; case 3: a[i] = i < n / 2 ? i : n - i; break;
    case 4: a[i] = (i % 17) * (r() % 3); break; case 5: a[i] = i + (r() % 10 == 0 ? r() % 50 : 0); break;
    case 6: a[i] = ((i / rl) % 2 ? rl - i % rl : i % rl) * (m > 10 ? 1 : 0) + (int)(r() % 2 * (m < 5)); break;
    case 7: a[i] = i % rl; break; case 8: a[i] = i < n - n / 20 ? i : r() % n; break; case 9: a[i] = i < n / 10 ? r() % n : i; break;
    case 10: a[i] = (i / rl) % 3 == 1 ? r() % m : i; break; case 11: a[i] = (r() % m) / (1 + (i % rl == 0)); break;
    case 12: a[i] = (n - i) / (1 + t % 5); break;                              // descending with equal keys
    case 13: a[i] = i < n / 3 ? i * 3 : r() % (3 * n); break;                  // sorted prefix spanning the range
    case 14: a[i] = i > n - n / 3 ? i : r() % n; break;                        // random + sorted suffix
    case 15: a[i] = ((i / rl) % 2 ? (rl - i % rl) / 2 : (i % rl) / 3); break;  // up/down runs with equal keys
  }
  if (pat == 11 && n > 1) { std::sort(a.begin(), a.end()); int s = r() % n, e = s + r() % (n - s); if (r() % 2) std::reverse(a.begin() + s, a.begin() + e); else std::rotate(a.begin(), a.begin() + s, a.end()); }
  return a;
}
int main(int argc, char** argv) {
  r.seed(argc > 1 ? atoi(argv[1]) : 1); long tests = atol(argc > 2 ? argv[2] : "300000"), bad = 0;
  for (long t = 0; t < tests; t++) {
    int n; auto a = pattern(t, n);
    auto ref = a; std::sort(ref.begin(), ref.end());
    { auto c = a; prefix_pivot::sort(c.begin(), c.end()); if (c != ref) { if (bad < 5) printf("bad int t=%ld n=%d\n", t, n); bad++; } }
    { auto c = a; prefix_pivot::sort_radix(c.begin(), c.end()); if (c != ref) { if (bad < 5) printf("bad radix t=%ld\n", t); bad++; } }
    if (t % 8 == 0) {                                   // greater<> and int64
      std::vector<long long> c(a.begin(), a.end()); prefix_pivot::sort(c.begin(), c.end(), std::greater<long long>());
      for (int i = 0; i < n; i++) if (c[i] != ref[n - 1 - i]) { bad++; break; } }
    if (t % 8 == 1) {                                   // struct: payload must travel with the key
      std::vector<Rec> c(n); for (int i = 0; i < n; i++) { c[i].key = a[i]; c[i].id = i; }
      prefix_pivot::sort(c.begin(), c.end(), [](const Rec& x, const Rec& y) { return x.key < y.key; });
      std::vector<char> seen(n, 0);
      for (int i = 0; i < n; i++) { if (c[i].key != ref[i] || a[c[i].id] != c[i].key || seen[c[i].id]) { bad++; break; } seen[c[i].id] = 1; } }
    if (t % 8 == 2) {                                   // strings (long enough to live on the heap)
      std::vector<std::string> c(n); for (int i = 0; i < n; i++) { char b[40]; snprintf(b, 40, "a-rather-long-string-%010d", a[i]); c[i] = b; }
      auto d = c; std::sort(d.begin(), d.end()); prefix_pivot::sort(c.begin(), c.end()); if (c != d) bad++; }
    if (t % 8 == 3) {                                   // move-only type
      std::vector<std::unique_ptr<int>> c; for (int x : a) c.emplace_back(new int(x));
      prefix_pivot::sort(c.begin(), c.end(), [](const std::unique_ptr<int>& x, const std::unique_ptr<int>& y) { return *x < *y; });
      for (int i = 0; i < n; i++) if (!c[i] || *c[i] != ref[i]) { bad++; break; } }
    if (t % 8 == 4) {                                   // no default constructor
      std::vector<NoDef> c; for (int x : a) c.emplace_back(x);
      prefix_pivot::sort(c.begin(), c.end(), [](const NoDef& x, const NoDef& y) { return x.k < y.k; });
      for (int i = 0; i < n; i++) if (c[i].k != ref[i]) { bad++; break; } }
    if (t % 8 == 5) {                                   // doubles with NaN: must not crash; non-NaN part must stay a permutation
      std::vector<double> c(a.begin(), a.end()); for (int i = 0; i < n; i += 7) c[i] = NAN;
      double sum = 0; for (double x : c) if (x == x) sum += x;
      prefix_pivot::sort(c.begin(), c.end()); double sum2 = 0; for (double x : c) if (x == x) sum2 += x;
      if (sum != sum2) bad++; }
  }
  printf("tests=%ld bad=%ld\n", tests, bad);
  return bad != 0;
}

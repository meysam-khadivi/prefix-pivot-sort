// Final benchmark, C++ part. Same data as the Rust, Go and Pascal parts.
// Every (type, n, pattern): a pool of distinct inputs (for small n), all
// algorithms run in turn (interleaved), best of ROUNDS rounds, ns per element.
// Build: g++ -O2 -march=native -std=c++17 bench.cpp -o bench_gcc
//        clang++ -O2 -march=native -std=c++17 bench.cpp -o bench_clang
// Run:   ./bench_gcc results.csv gcc
#include "../../cpp/prefix_pivot_sort.hpp"
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <functional>
#include <type_traits>
#include <vector>
#include "pdqsort.h"
#include "timsort.hpp"
#include <chrono>
#include <cstdio>
#include <string>

struct Rec { int32_t key; char payload[28]; };
inline bool operator<(const Rec& a, const Rec& b) { return a.key < b.key; }
template<class T> T mk(int64_t v);
template<> int32_t mk<int32_t>(int64_t v) { return (int32_t)v; }
template<> double mk<double>(int64_t v) { return v * 0.5 + 0.25; }
template<> Rec mk<Rec>(int64_t v) { Rec r; r.key = (int32_t)v; memset(r.payload, (int)(v & 0x7f), 28); return r; }
template<> std::string mk<std::string>(int64_t v) { char b[32]; snprintf(b, 32, "item_%010lld", (long long)v); return b; }
template<class T> bool keyEq(const T& a, const T& b) { return !(a < b) && !(b < a); }

struct SM { uint64_t s; uint64_t next() { s += 0x9E3779B97F4A7C15ull; uint64_t z = s; z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ull; z = (z ^ (z >> 27)) * 0x94D049BB133111EBull; return z ^ (z >> 31); } };
const char* PAT[] = {"random", "sorted", "reversed", "nearly sorted (1%)", "few distinct (4)", "up-then-down",
  "sorted + random tail", "sorted, big first", "3 runs (up/down/up)", "random head + sorted", "reversed, equal keys"};
const int NPAT = 11;
std::vector<int64_t> pattern(int k, int64_t n, int64_t copy) {
  SM r{(uint64_t)(1000 + k + 1000003 * copy)}; std::vector<int64_t> a(n);
  for (int64_t i = 0; i < n; i++) switch (k) {
    case 0: a[i] = (int64_t)(r.next() % 2000000000); break;
    case 1: case 3: case 6: a[i] = i; break;
    case 2: a[i] = n - i; break;
    case 4: a[i] = (int64_t)(r.next() % 4); break;
    case 5: a[i] = i < n / 2 ? i : n - i; break;
    case 7: a[i] = i + 1; break;
    case 8: a[i] = i < n / 3 ? i : (i < 2 * (n / 3) ? n - i : i - n / 2); break;
    case 9: a[i] = i < n / 10 ? (int64_t)(r.next() % (uint64_t)n) : i; break;
    default: a[i] = (n - i) / 4; break;
  }
  if (k == 3) for (int64_t t = 0; t < n / 100 + 1; t++) { uint64_t x = r.next() % n, y = r.next() % n; std::swap(a[x], a[y]); }
  if (k == 6) for (int64_t i = n - n / 20; i < n; i++) a[i] = (int64_t)(r.next() % (uint64_t)n);
  if (k == 7) a[0] = n + 5;
  return a;
}
template<class T> struct Algo { const char* name; std::function<void(T*, long)> f; };
static FILE* csv; static const char* compiler;
const int ROUNDS = 5;

template<class T> void runType(const char* tname, std::vector<Algo<T>> algos, std::vector<long> sizes, long perRound) {
  for (long n : sizes) for (int k = 0; k < NPAT; k++) {
    long pool = std::max(1L, std::min(64L, perRound / n));
    long reps = std::max(1L, perRound / (n * pool));
    std::vector<T> src(n * pool);
    for (long p = 0; p < pool; p++) { auto pv = pattern(k, n, p); for (long i = 0; i < n; i++) src[p * n + i] = mk<T>(pv[i]); }
    std::vector<T> ref(src.begin(), src.begin() + n); std::sort(ref.begin(), ref.end());
    std::vector<T> work(n * pool);
    std::vector<double> best(algos.size(), 1e300);
    for (size_t a = 0; a < algos.size(); a++) {            // correctness first
      std::vector<T> w(src.begin(), src.begin() + n); algos[a].f(w.data(), n);
      for (long i = 0; i < n; i++) if (!keyEq(w[i], ref[i])) { fprintf(stderr, "WRONG %s %s %ld %s\n", algos[a].name, tname, n, PAT[k]); break; }
    }
    for (int r = 0; r < ROUNDS; r++) for (size_t a = 0; a < algos.size(); a++) {
      double tot = 0;
      for (long rep = 0; rep < reps; rep++) {
        std::copy(src.begin(), src.end(), work.begin());
        auto t0 = std::chrono::steady_clock::now();
        for (long p = 0; p < pool; p++) algos[a].f(work.data() + p * n, n);
        tot += std::chrono::duration<double, std::nano>(std::chrono::steady_clock::now() - t0).count();
      }
      best[a] = std::min(best[a], tot / (double)(reps * pool * n));
    }
    for (size_t a = 0; a < algos.size(); a++) fprintf(csv, "C++,%s,%s,%ld,\"%s\",%s,%.3f\n", compiler, tname, n, PAT[k], algos[a].name, best[a]);
    fflush(csv); fprintf(stderr, "%s %s n=%ld %s done\n", compiler, tname, n, PAT[k]);
  }
}
template<class T> std::vector<Algo<T>> algos() {
  return {
    {"Prefix Pivot Sort", [](T* a, long n) { prefix_pivot::sort(a, a + n); }},
    {"pdqsort", [](T* a, long n) { pdqsort(a, a + n); }},
    {"std::sort", [](T* a, long n) { std::sort(a, a + n); }},
    {"Timsort", [](T* a, long n) { gfx::timsort(a, a + n); }},
  };
}
int main(int argc, char** argv) {
  csv = fopen(argv[1], "w"); compiler = argc > 2 ? argv[2] : "?";
  fprintf(csv, "lang,compiler,type,n,pattern,algo,ns_per_element\n");
  std::vector<long> S = {1000, 100000, 1000000};
  { auto a = algos<int32_t>(); a.insert(a.begin() + 1, Algo<int32_t>{"Prefix Pivot Sort + radix", [](int32_t* x, long n) { prefix_pivot::sort_radix(x, x + n); }});
    runType<int32_t>("int32", a, S, 2000000); }
  runType<double>("double", algos<double>(), S, 2000000);
  runType<Rec>("struct (32 bytes)", algos<Rec>(), S, 2000000);
  runType<std::string>("string", algos<std::string>(), {1000, 100000}, 600000);
}

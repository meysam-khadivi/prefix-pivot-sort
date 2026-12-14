#!/bin/sh
# Builds and runs the benchmark in every language, one after another (not in
# parallel: less noise), writes results/results_*.csv and prints the summary.
# Needs: g++, clang++, cargo, go, fpc, python3. Takes about an hour.
set -e
cd "$(dirname "$0")"
B=$(pwd)
mkdir -p build results
g++ -O2 -march=native -std=c++17 cpp/bench.cpp -o build/bench_gcc
clang++ -O2 -march=native -std=c++17 cpp/bench.cpp -o build/bench_clang
(cd ../rust && RUSTFLAGS="-C target-cpu=native" cargo build --release --example bench) && cp ../rust/target/release/examples/bench build/bench_rust
(cd go && go build -o "$B/build/bench_go" .)
(cd pascal && fpc -O3 -Fu../../pascal -FE"$B/build" BenchPrefixPivotSort.dpr -o"$B/build/bench_pascal")
build/bench_gcc results/results_cpp_gcc.csv gcc 2> build/log_gcc.txt
build/bench_clang results/results_cpp_clang.csv clang 2> build/log_clang.txt
build/bench_rust results/results_rust.csv 2> build/log_rust.txt
build/bench_go results/results_go.csv 2> build/log_go.txt
build/bench_pascal results/results_pascal.csv 2> build/log_pascal.txt
python3 summary.py results

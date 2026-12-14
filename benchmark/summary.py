"""Summarises results/results_*.csv as Markdown tables (used for README.md).
Usage: python3 summary.py [results_dir]"""
import collections, csv, glob, math, os, sys

d = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), 'results')
REF = {('C++', 'gcc'): 'pdqsort', ('C++', 'clang'): 'pdqsort', ('Rust', 'rustc'): 'sort_unstable (ipnsort)',
       ('Go', 'go'): 'slices.Sort (pdqsort)', ('Pascal', 'fpc'): 'TArrayHelper.Sort (library)'}
LABEL = {('C++', 'gcc'): 'C++ (g++)', ('C++', 'clang'): 'C++ (clang++)', ('Rust', 'rustc'): 'Rust',
         ('Go', 'go'): 'Go', ('Pascal', 'fpc'): 'Pascal (FPC)'}
data = collections.defaultdict(dict)   # (lang, comp) -> {(type, n, pattern): {algo: ns}}
pats = []
for f in sorted(glob.glob(os.path.join(d, 'results_*.csv'))):
    for r in csv.DictReader(open(f)):
        if not r['ns_per_element']:
            continue
        if r['pattern'] not in pats:
            pats.append(r['pattern'])
        data[(r['lang'], r['compiler'])].setdefault((r['type'], int(r['n']), r['pattern']), {})[r['algo']] = float(r['ns_per_element'])

def gm(xs):
    return math.exp(sum(map(math.log, xs)) / len(xs)) if xs else float('nan')

print('| Language | compared with | random data | structured data (10 patterns) | all |')
print('|---|---|---:|---:|---:|')
for lc in REF:
    if lc not in data:
        continue
    cases, ref = data[lc], REF[lc]
    def ratio(flt):
        return gm([v[ref] / v['Prefix Pivot Sort'] for k, v in cases.items() if flt(k) and ref in v and 'Prefix Pivot Sort' in v])
    print(f'| {LABEL[lc]} | {ref} | {ratio(lambda k: k[2] == "random"):.2f}x | '
          f'{ratio(lambda k: k[2] != "random"):.2f}x | {ratio(lambda k: True):.2f}x |')
print()
print('int32, n = 1,000,000, nanoseconds per element (Prefix Pivot Sort / standard library sort):')
print()
lcs = [lc for lc in REF if lc in data]
print('| pattern | ' + ' | '.join(LABEL[lc] for lc in lcs) + ' |')
print('|---|' + '---:|' * len(lcs))
for p in pats:
    row = []
    for lc in lcs:
        v = data[lc].get(('int32', 1000000, p), {})
        a, b = v.get('Prefix Pivot Sort'), v.get(REF[lc])
        row.append(f'{a:.2f} / {b:.2f}' if a and b else '-')
    print(f'| {p} | ' + ' | '.join(row) + ' |')

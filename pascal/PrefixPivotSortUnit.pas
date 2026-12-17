unit PrefixPivotSortUnit;
{
  Prefix Pivot Sort - final version (Pascal: Delphi and Free Pascal)
  ==============================================================
  Meysam's quick sort from 2007 (pivot = end of the sorted prefix, the
  "header" hint) grown into a complete adaptive sort. The same algorithm as
  the final C++, Rust and Go versions, without the parts that only pay off
  with an optimizing C++/Rust compiler (sorting networks, Lomuto partition).

  Paper: M. Khadiviboroujeni, arXiv:2612.25605 (2026), https://arxiv.org/abs/2612.25605

  1) Run scan (from Timsort): natural ascending runs and descending runs
     (also with equal keys) are found; descending ones are reversed. If the
     runs cover most of the array, the unsorted pieces are quick sorted and
     everything is merged with galloping merges. On random data the scan
     gives up after about n/4 items.
  2) Quick sort core:
     - sorted prefix ("header", the 2007 idea): pivot = last item of the
       sorted prefix, only the rest is partitioned;
     - sorted suffix ("trailer"): the mirror image;
     - 4 samples decide how: none above the pivot = useless split, skip;
       samples in order = nearly sorted, the original 2007 partition;
       otherwise the branchless block partition;
     - otherwise ninther pivot (median of 3 medians of 3), branchless block
       partition (pdqsort / BlockQuicksort), branchy Hoare partition when
       the samples look sorted;
     - equal keys: if the pivot equals the item before the range, all keys
       equal to it are split off in one pass;
     - pattern breaking and a heap sort fallback after too many bad splits:
       worst case O(n log n).
  Not stable. Extra memory: none for random data, at most n/2 items for merges.

  TItem: Integer by default. Any type with a total order for "<" and "<="
  works (Int64, Cardinal, string, ...). Not Double with NaN values: NaN has
  no order and the unguarded loops rely on one. PrefixPivotSortRadix
  exists only for TItem = Integer.

  Changes against version 5 (found in the final review):
   - descending runs with equal keys (e.g. 9 9 8 8 7 7) were not found:
     ~6.7x slower than pdqsort on such data; now O(n);
   - the sorted prefix/suffix pivot is used only if 4 samples of the rest
     show that it splits something, and nearly sorted rests keep the cheap
     original partition;
   - sample index arithmetic in Int64 (no overflow for huge arrays).
}
{$IFDEF FPC}{$MODE DELPHI}{$ENDIF}
{$DEFINE ITEM_IS_INTEGER}   // remove when TItem is changed

interface

type
  TItem = Integer;

procedure PrefixPivotSort(var list: array of TItem);
{$IFDEF ITEM_IS_INTEGER}
procedure PrefixPivotSortRadix(var list: array of Integer);
{$ENDIF}

implementation

type
  TItemArray = array of TItem;

const
  MINRUN = 32;        // shorter natural runs are not worth merging
  MAX_BLOCKS = 256;
  MIN_GALLOP = 7;     // after this many wins in a row the merge starts galloping
  BLOCK = 64;

type
  TOffsets = array[0..BLOCK - 1] of Byte;

procedure Swap(var list: array of TItem; i, j: Integer); inline;
var
  t: TItem;
begin
  t := list[i]; list[i] := list[j]; list[j] := t;
end;

procedure ReverseRange(var list: array of TItem; i, j: Integer);
begin
  while i < j do
  begin
    Swap(list, i, j);
    Inc(i); Dec(j);
  end;
end;

{ ---------------- small helpers ---------------- }

{ insertion sort of list[min..max]; list[min..header] is already sorted }
procedure InsertionSort(var list: array of TItem; min, max, header: Integer);
var
  i, k: Integer;
  v: TItem;
begin
  if header < min then header := min;
  for i := header + 1 to max do
  begin
    v := list[i];
    if v < list[i - 1] then
    begin
      k := i - 1;
      while (k >= min) and (v < list[k]) do
      begin
        list[k + 1] := list[k];
        Dec(k);
      end;
      list[k + 1] := v;
    end;
  end;
end;

{ the same, "unguarded": needs list[min-1] <= every item of the range (true
  for every range except the leftmost one: list[min-1] is a pivot) }
procedure InsertionSortUnguarded(var list: array of TItem; min, max, header: Integer);
var
  i, k: Integer;
  v: TItem;
begin
  if header < min then header := min;
  for i := header + 1 to max do
  begin
    v := list[i];
    if v < list[i - 1] then
    begin
      k := i - 1;
      repeat
        list[k + 1] := list[k];
        Dec(k);
      until not (v < list[k]);
      list[k + 1] := v;
    end;
  end;
end;

{ insertion sort that gives up after moving 8 items (pdqsort) }
function PartialInsertionSort(var list: array of TItem; min, max: Integer): Boolean;
var
  i, k, moved: Integer;
  v: TItem;
begin
  Result := False;
  moved := 0;
  for i := min + 1 to max do
    if list[i] < list[i - 1] then
    begin
      v := list[i];
      k := i - 1;
      while (k >= min) and (v < list[k]) do
      begin
        list[k + 1] := list[k];
        Dec(k);
      end;
      list[k + 1] := v;
      Inc(moved, i - 1 - k);
      if moved > 8 then Exit;
    end;
  Result := True;
end;

procedure SiftDown(var list: array of TItem; base, root, count: Integer);
var
  child: Int64;
  v: TItem;
begin
  v := list[base + root];
  while True do
  begin
    child := 2 * Int64(root) + 1;
    if child >= count then Break;
    if (child + 1 < count) and (list[base + child] < list[base + child + 1]) then
      Inc(child);
    if not (v < list[base + child]) then Break;
    list[base + root] := list[base + child];
    root := child;
  end;
  list[base + root] := v;
end;

procedure HeapSort(var list: array of TItem; min, max: Integer);
var
  n, i: Integer;
begin
  n := max - min + 1;
  for i := n div 2 - 1 downto 0 do
    SiftDown(list, min, i, n);
  for i := n - 1 downto 1 do
  begin
    Swap(list, min, min + i);
    SiftDown(list, min, 0, i);
  end;
end;

{ sorts 3 items, returns how many swaps were needed (0 = already in order) }
function Sort3(var list: array of TItem; a, b, c: Integer): Integer;
begin
  Result := 0;
  if list[b] < list[a] then begin Swap(list, a, b); Inc(Result); end;
  if list[c] < list[b] then begin Swap(list, b, c); Inc(Result); end;
  if list[b] < list[a] then begin Swap(list, a, b); Inc(Result); end;
end;

{ ---------------- partitions ----------------
  pivot list[s], partition list[s+1..e]; items < pivot go left.
  Result = final pivot position; already = nothing had to move. }

{ classic Hoare partition; used when the samples say "nearly sorted" }
function HoarePartition(var list: array of TItem; s, e: Integer;
  out already: Boolean): Integer;
var
  i, j: Integer;
  piv: TItem;
begin
  piv := list[s]; i := s; j := e + 1;
  already := True;
  while True do
  begin
    repeat Inc(i); until (i > e) or not (list[i] < piv);
    repeat Dec(j); until not (piv < list[j]);       // list[s] stops it
    if i >= j then Break;
    Swap(list, i, j);
    already := False;
  end;
  Swap(list, s, j);
  Result := j;
end;

{ Branchless block scan: the comparison result (0 or 1) is ADDED, there is
  no "if". Small separate functions, so that the compiler keeps the counter
  in a register (FPC kept it in memory inside the big BlockPartition).
  FillLeft  : offsets of list[first .. first+count-1] that belong right.
  FillRight : offsets i (1..count) of list[last-i] that belong left.
  The Eq versions are for the equal-key partition (keys <= pivot go left). }
function FillLeft(const list: array of TItem; first, count: Integer; const piv: TItem;
  var off: TOffsets): Integer;
var
  i, c: Integer;
begin
  c := 0;
  for i := 0 to count - 1 do
  begin
    off[c] := i;
    Inc(c, Ord(not (list[first + i] < piv)));
  end;
  Result := c;
end;

function FillLeftEq(const list: array of TItem; first, count: Integer; const piv: TItem;
  var off: TOffsets): Integer;
var
  i, c: Integer;
begin
  c := 0;
  for i := 0 to count - 1 do
  begin
    off[c] := i;
    Inc(c, Ord(piv < list[first + i]));
  end;
  Result := c;
end;

function FillRight(const list: array of TItem; last, count: Integer; const piv: TItem;
  var off: TOffsets): Integer;
var
  i, c: Integer;
begin
  c := 0;
  for i := 1 to count do
  begin
    off[c] := i;
    Inc(c, Ord(list[last - i] < piv));
  end;
  Result := c;
end;

function FillRightEq(const list: array of TItem; last, count: Integer; const piv: TItem;
  var off: TOffsets): Integer;
var
  i, c: Integer;
begin
  c := 0;
  for i := 1 to count do
  begin
    off[c] := i;
    Inc(c, Ord(not (piv < list[last - i])));
  end;
  Result := c;
end;

{ Branchless block partition (pdqsort's version of BlockQuicksort by
  Edelkamp & Weiss). orEqual = True: keys <= pivot go left (equal keys). }
function BlockPartition(var list: array of TItem; s, e: Integer;
  orEqual: Boolean; out already: Boolean): Integer;
var
  first, last, baseL, baseR, nL, nR, sL, sR, num, unknown,
  lsplit, rsplit, k: Integer;
  piv, tmp: TItem;
  offL, offR: TOffsets;                      // filled before use
begin
  piv := list[s];
  first := s; last := e + 1;
  // first item from the left that belongs right, and from the right that belongs left
  if orEqual then
  begin
    repeat Inc(first); until (first > e) or (piv < list[first]);
    repeat Dec(last); until (last <= first) or not (piv < list[last]);
  end
  else
  begin
    repeat Inc(first); until (first > e) or not (list[first] < piv);
    repeat Dec(last); until (last <= first) or (list[last] < piv);
  end;
  already := first >= last;
  if not already then
  begin
    Swap(list, first, last);
    Inc(first);                                // unknown part = list[first .. last-1]
    baseL := first; baseR := last;
    nL := 0; nR := 0; sL := 0; sR := 0;
    while first < last do
    begin
      // how many items each side looks at in this round
      unknown := last - first;
      if nL = 0 then
      begin
        if nR = 0 then lsplit := unknown div 2 else lsplit := unknown;
      end
      else lsplit := 0;
      if nR = 0 then rsplit := unknown - lsplit else rsplit := 0;
      if lsplit > BLOCK then lsplit := BLOCK;
      if rsplit > BLOCK then rsplit := BLOCK;
      // nL / nR are 0 whenever a side is filled
      if lsplit > 0 then
        if orEqual then nL := FillLeftEq(list, first, lsplit, piv, offL)
        else nL := FillLeft(list, first, lsplit, piv, offL);
      if rsplit > 0 then
        if orEqual then nR := FillRightEq(list, last, rsplit, piv, offR)
        else nR := FillRight(list, last, rsplit, piv, offR);
      Inc(first, lsplit);
      Dec(last, rsplit);
      if nL < nR then num := nL else num := nR;
      if num > 0 then
      begin
        if nL = nR then
          // plain swaps keep descending input O(n)
          for k := 0 to num - 1 do
            Swap(list, baseL + offL[sL + k], baseR - offR[sR + k])
        else
        begin
          // cyclic permutation: num + 1 moves instead of 3 * num
          tmp := list[baseL + offL[sL]];
          list[baseL + offL[sL]] := list[baseR - offR[sR]];
          for k := 1 to num - 1 do
          begin
            list[baseR - offR[sR + k - 1]] := list[baseL + offL[sL + k]];
            list[baseL + offL[sL + k]] := list[baseR - offR[sR + k]];
          end;
          list[baseR - offR[sR + num - 1]] := tmp;
        end;
      end;
      Dec(nL, num); Dec(nR, num); Inc(sL, num); Inc(sR, num);
      if nL = 0 then begin sL := 0; baseL := first; end;
      if nR = 0 then begin sR := 0; baseR := last; end;
    end;
    // the unknown part is empty; put the misplaced items left on one side in place
    if nL > 0 then
    begin
      while nL > 0 do
      begin
        Dec(nL); Dec(last);
        Swap(list, baseL + offL[sL + nL], last);
      end;
      first := last;
    end;
    if nR > 0 then
      while nR > 0 do
      begin
        Dec(nR);
        Swap(list, baseR - offR[sR + nR], first);
        Inc(first);
      end;
  end;
  Result := first - 1;
  list[s] := list[Result];
  list[Result] := piv;
end;

{ ---------------- quick sort core ----------------
  Sorts list[min..max]. list[min..header] is known sorted, list[trailer..max]
  is known sorted (trailer > max = nothing known). leftmost = no pivot
  before min. mixed = an enclosing range already showed disorder (skip the
  suffix scan and the descending test). }
procedure Core(var list: array of TItem; min, max, header, trailer, budget: Integer;
  allowPrefix, leftmost, mixed: Boolean);
var
  n, p, q, i, j, m, s, ln, rn, disorder, rmin, rtr, a, b, c, d: Integer;
  r: Int64;
  num: TItem;
  already, unbalanced, allowSuffix, dummy, useIt: Boolean;
begin
  allowSuffix := not mixed;
  while True do
  begin
    n := max - min + 1;
    if n <= 24 then
    begin
      if leftmost then InsertionSort(list, min, max, header)
      else InsertionSortUnguarded(list, min, max, header);
      Exit;
    end;

    // 1) skip the sorted ascending prefix (the 2007 idea)
    if header < min then p := min else p := header;
    while (p < max) and not (list[p + 1] < list[p]) do
      Inc(p);
    if p = max then Exit;

    // 1b) whole range non-increasing (equal keys allowed) -> reverse it
    if (not mixed) and not (list[min] < list[p]) then   // list[min..p] all equal
    begin
      q := p;
      while (q < max) and not (list[q] < list[q + 1]) do
        Inc(q);
      if q = max then
      begin
        ReverseRange(list, min, max);
        Exit;
      end;
    end;

    // 2a) prefix pivot (2007 idea): pivot = last item of the sorted prefix, the
    //     prefix is not touched again. 4 samples of the rest decide: none
    //     above the pivot -> useless split, skip; samples in order -> the
    //     rest is nearly sorted: original partition (few swaps); otherwise
    //     the branchless block partition.
    if allowPrefix and (p - min >= n div 4) then
    begin
      r := max - p;
      a := p + 1 + Integer(r div 8); b := p + 1 + Integer((3 * r) div 8);
      c := p + 1 + Integer((5 * r) div 8); d := p + 1 + Integer((7 * r) div 8);
      if (list[p] < list[a]) or (list[p] < list[b]) or (list[p] < list[c]) or (list[p] < list[d]) then
      begin
        if not (list[b] < list[a]) and not (list[c] < list[b]) and not (list[d] < list[c]) then
        begin
          i := p; j := max + 1; num := list[p];
          repeat
            repeat Inc(i); until (i > max) or (num < list[i]);
            repeat Dec(j); until (list[j] < num);    // list[p+1] < num stops it
            if i < j then Swap(list, i, j);
          until i > j;
          Swap(list, p, j);
        end
        else
          j := BlockPartition(list, p, max, False, dummy);
        if (max - j) < (max - p) div 8 then
          allowPrefix := False;          // peeled off too little
        if j - min < max - j then
        begin
          Core(list, min, j - 1, p - 1, max + 1, budget, allowPrefix, leftmost, mixed);
          min := j + 1; header := j + 1; trailer := max + 1; leftmost := False;
        end
        else
        begin
          Core(list, j + 1, max, j + 1, max + 1, budget, allowPrefix, False, mixed);
          max := j - 1; header := p - 1; trailer := max + 1;
        end;
        Continue;
      end;
    end;

    // 2b) sorted suffix ("trailer"): pivot = first (smallest) item of the
    //     suffix, only the part before it is partitioned (same 4 samples test)
    if allowSuffix then
    begin
      if trailer <= max then q := trailer else q := max;
      while (q > p + 1) and not (list[q] < list[q - 1]) do
        Dec(q);
      useIt := max - q + 1 >= n div 4;
      a := min; b := min; c := min; d := min;
      if useIt then
      begin
        r := q - min;
        a := min + Integer(r div 8); b := min + Integer((3 * r) div 8);
        c := min + Integer((5 * r) div 8); d := min + Integer((7 * r) div 8);
        useIt := (list[a] < list[q]) or (list[b] < list[q]) or (list[c] < list[q]) or (list[d] < list[q]);
      end;
      if useIt then
      begin
        if not (list[b] < list[a]) and not (list[c] < list[b]) and not (list[d] < list[c]) then
        begin
          num := list[q];
          i := min - 1; j := q;
          while True do
          begin
            repeat Inc(i); until not (list[i] < num);   // list[q] stops it
            repeat Dec(j); until (j < min) or (list[j] < num);
            if i >= j then Break;
            Swap(list, i, j);
          end;
          if i < q then Swap(list, i, q);
        end
        else
        begin
          Swap(list, min, q);            // pivot to the front, partition list[min+1..q]
          i := BlockPartition(list, min, q, False, dummy);
        end;
        // now list[min..i-1] < pivot = list[i] <= list[i+1..q], list[q+1..max] sorted
        if (i - min) < (q - min) div 8 then
          allowSuffix := False;          // peeled off too little
        rmin := i + 1;                   // right part, sorted from rtr on
        if i < q then rtr := q + 1 else rtr := i + 1;
        if i - min < max - i then
        begin
          Core(list, min, i - 1, min, i, budget, True, leftmost, mixed);
          if rtr > max then
          begin
            if rmin > max then Exit;
          end
          else if rtr <= rmin then Exit;
          min := rmin; header := rmin; trailer := rtr; leftmost := False;
        end
        else
        begin
          if (rmin <= max) and (rtr > rmin) then
            Core(list, rmin, max, rmin, rtr, budget, True, False, mixed);
          max := i - 1; header := min; trailer := max + 1;
        end;
        Continue;
      end;
    end;

    // 2c) ninther / median of 3. disorder = swaps needed to sort the
    //     samples: 0 = looks sorted (branchy Hoare partition, well predicted)
    m := min + n div 2;
    if n > 128 then
    begin
      s := n div 8;
      disorder := Sort3(list, min, min + s, min + 2 * s)
                + Sort3(list, m - s, m, m + s)
                + Sort3(list, max - 2 * s, max - s, max)
                + Sort3(list, min + s, m, max - s);
    end
    else
      disorder := 1 + Sort3(list, min, m, max);  // 3 samples prove nothing
    Swap(list, min, m);

    // many equal keys: pivot equals the item just before this range
    if (not leftmost) and not (list[min - 1] < list[min]) then
    begin
      j := BlockPartition(list, min, max, True, already);
      min := j + 1; header := j + 1; trailer := max + 1;
      Continue;                          // keys equal to the pivot are done
    end;

    if disorder = 0 then
      j := HoarePartition(list, min, max, already)
    else
    begin
      j := BlockPartition(list, min, max, False, already);
      mixed := True;
    end;
    ln := j - min; rn := max - j;
    unbalanced := (ln < n div 8) or (rn < n div 8);
    if unbalanced then
    begin
      Dec(budget);
      if budget <= 0 then
      begin
        HeapSort(list, min, max);      // guarantees O(n log n)
        Exit;
      end;
      if ln >= 24 then
      begin
        Swap(list, min, min + ln div 4);
        Swap(list, j - 1, j - ln div 4);
      end;
      if rn >= 24 then
      begin
        Swap(list, j + 1, j + 1 + rn div 4);
        Swap(list, max, max - rn div 4);
      end;
      mixed := False;                  // maybe a pattern: look for structure again
    end;
    if already and not unbalanced then
      if PartialInsertionSort(list, min, j - 1) and
         PartialInsertionSort(list, j + 1, max) then Exit;
    if ln < rn then
    begin
      Core(list, min, j - 1, min, j, budget, True, leftmost, mixed);
      min := j + 1; header := j + 1; trailer := max + 1; leftmost := False;
    end
    else
    begin
      Core(list, j + 1, max, j + 1, max + 1, budget, True, False, mixed);
      max := j - 1; header := min; trailer := max + 1;
    end;
    allowPrefix := True; allowSuffix := not mixed;
  end;
end;

procedure SortRange(var list: array of TItem; min, max, header: Integer);
var
  n, budget: Integer;
begin
  n := max - min + 1;
  if n < 2 then Exit;
  budget := 1;
  while (Int64(1) shl budget) < n do Inc(budget);
  Core(list, min, max, header, max + 1, budget, True, True, False);
end;

{ ---------------- galloping merge (Timsort) ----------------
  exponential searches on the sorted a[s .. s+len-1]; results are counts
  relative to s }

{ number of items < key }
function LowerLeft(const a: array of TItem; s, len: Integer; const key: TItem): Integer;
var
  lo, hi, m: Int64;
begin
  lo := 0; hi := 1;
  while (hi <= len) and (a[s + hi - 1] < key) do
  begin
    lo := hi; hi := hi * 2;
  end;
  if hi > len then hi := len;
  while lo < hi do
  begin
    m := (lo + hi) div 2;
    if a[s + m] < key then lo := m + 1 else hi := m;
  end;
  Result := lo;
end;

{ number of items <= key }
function UpperLeft(const a: array of TItem; s, len: Integer; const key: TItem): Integer;
var
  lo, hi, m: Int64;
begin
  lo := 0; hi := 1;
  while (hi <= len) and not (key < a[s + hi - 1]) do
  begin
    lo := hi; hi := hi * 2;
  end;
  if hi > len then hi := len;
  while lo < hi do
  begin
    m := (lo + hi) div 2;
    if key < a[s + m] then hi := m else lo := m + 1;
  end;
  Result := lo;
end;

{ same results, but the search starts from the right end }
function LowerRight(const a: array of TItem; s, len: Integer; const key: TItem): Integer;
var
  k, lo, hi, m: Int64;
begin
  k := 1;
  while (k <= len) and not (a[s + len - k] < key) do k := k * 2;
  if k <= len then lo := len - k + 1 else lo := 0;
  hi := len - k div 2;
  while lo < hi do
  begin
    m := (lo + hi) div 2;
    if a[s + m] < key then lo := m + 1 else hi := m;
  end;
  Result := lo;
end;

function UpperRight(const a: array of TItem; s, len: Integer; const key: TItem): Integer;
var
  k, lo, hi, m: Int64;
begin
  k := 1;
  while (k <= len) and (key < a[s + len - k]) do k := k * 2;
  if k <= len then lo := len - k + 1 else lo := 0;
  hi := len - k div 2;
  while lo < hi do
  begin
    m := (lo + hi) div 2;
    if key < a[s + m] then hi := m else lo := m + 1;
  end;
  Result := lo;
end;

{ A = list[a .. a+na-1] is copied to buf and merged forward with B }
procedure MergeLo(var list: array of TItem; a, na, nb: Integer; var buf: TItemArray);
var
  d, pa, pb, eb, ca, cb, k, k2, t: Integer;
begin
  for t := 0 to na - 1 do buf[t] := list[a + t];
  d := a; pa := 0; pb := a + na; eb := a + na + nb;
  while (pa < na) and (pb < eb) do
  begin
    ca := 0; cb := 0;
    while True do                          // one item at a time
      if list[pb] < buf[pa] then
      begin
        list[d] := list[pb]; Inc(d); Inc(pb); ca := 0; Inc(cb);
        if (cb >= MIN_GALLOP) or (pb = eb) then Break;
      end
      else
      begin
        list[d] := buf[pa]; Inc(d); Inc(pa); cb := 0; Inc(ca);
        if (ca >= MIN_GALLOP) or (pa = na) then Break;
      end;
    if (pa = na) or (pb = eb) then Break;
    while True do                          // galloping: whole blocks
    begin
      k := UpperLeft(buf, pa, na - pa, list[pb]);
      for t := 1 to k do begin list[d] := buf[pa]; Inc(d); Inc(pa); end;
      if pa = na then Break;
      k2 := LowerLeft(list, pb, eb - pb, buf[pa]);
      for t := 1 to k2 do begin list[d] := list[pb]; Inc(d); Inc(pb); end;
      if pb = eb then Break;
      if (k < MIN_GALLOP) and (k2 < MIN_GALLOP) then Break;
    end;
  end;
  while pa < na do
  begin
    list[d] := buf[pa]; Inc(d); Inc(pa);
  end;
end;

{ B = list[a+na .. a+na+nb-1] is copied to buf and merged backward with A }
procedure MergeHi(var list: array of TItem; a, na, nb: Integer; var buf: TItemArray);
var
  d, pa, pb, ca, cb, k, k2, t: Integer;
begin
  for t := 0 to nb - 1 do buf[t] := list[a + na + t];
  d := a + na + nb - 1; pa := a + na - 1; pb := nb - 1;
  while (pa >= a) and (pb >= 0) do
  begin
    ca := 0; cb := 0;
    while True do
      if buf[pb] < list[pa] then
      begin
        list[d] := list[pa]; Dec(d); Dec(pa); cb := 0; Inc(ca);
        if (ca >= MIN_GALLOP) or (pa < a) then Break;
      end
      else
      begin
        list[d] := buf[pb]; Dec(d); Dec(pb); ca := 0; Inc(cb);
        if (cb >= MIN_GALLOP) or (pb < 0) then Break;
      end;
    if (pa < a) or (pb < 0) then Break;
    while True do
    begin
      k := (pa - a + 1) - UpperRight(list, a, pa - a + 1, buf[pb]);   // A items > buf[pb]
      for t := 1 to k do begin list[d] := list[pa]; Dec(d); Dec(pa); end;
      if pa < a then Break;
      k2 := (pb + 1) - LowerRight(buf, 0, pb + 1, list[pa]);         // B items >= list[pa]
      for t := 1 to k2 do begin list[d] := buf[pb]; Dec(d); Dec(pb); end;
      if pb < 0 then Break;
      if (k < MIN_GALLOP) and (k2 < MIN_GALLOP) then Break;
    end;
  end;
  while pb >= 0 do
  begin
    list[d] := buf[pb]; Dec(d); Dec(pb);
  end;
end;

{ merge the sorted list[a .. a+na-1] and list[a+na .. a+na+nb-1] }
procedure MergeRuns(var list: array of TItem; a, na, nb: Integer; var buf: TItemArray);
var
  k, need: Integer;
begin
  if (na = 0) or (nb = 0) then Exit;
  if not (list[a + na] < list[a + na - 1]) then Exit;      // already in order
  k := UpperLeft(list, a, na, list[a + na]);               // A items <= B[0] stay
  Inc(a, k); Dec(na, k);
  nb := LowerRight(list, a + na, nb, list[a + na - 1]);    // B items >= A[last] stay
  if (na = 0) or (nb = 0) then Exit;
  if na < nb then need := na else need := nb;
  if Length(buf) < need then SetLength(buf, need);
  if na <= nb then MergeLo(list, a, na, nb, buf)
  else MergeHi(list, a, na, nb, buf);
end;

{ ---------------- run scan (Timsort idea) ----------------
  True: the list is sorted now. False: no useful runs (nothing changed
  except reversed descending runs); firstEnd = end of the first ascending run. }
function SortByRuns(var list: array of TItem; out firstEnd: Integer): Boolean;
var
  n, i, j, w, k, dn, up, len, nb, best, maxb: Integer;
  unsortedTotal, bl, sz: Int64;
  desc, open, bail: Boolean;
  bs: array[0..MAX_BLOCKS] of Integer;        // block starts
  bsorted: array[0..MAX_BLOCKS] of Boolean;
  buf: TItemArray;
begin
  Result := True;
  n := Length(list);

  // 1) run scan
  maxb := n div 128;                           // many short blocks do not pay
  if maxb < 4 then maxb := 4;
  if maxb > MAX_BLOCKS then maxb := MAX_BLOCKS;
  nb := 0; unsortedTotal := 0; firstEnd := 0;
  open := False; bail := False;
  i := 0;
  while i < n do
  begin
    if i = n - 1 then                          // a single item is left
    begin
      if not open then
      begin
        if nb >= maxb then begin bail := True; Break; end;
        bs[nb] := i; bsorted[nb] := False; Inc(nb);
      end;
      Break;
    end;
    j := i + 1;
    if list[j] < list[i] then
    begin                                      // non-increasing
      desc := True;
      Inc(j);
      while (j < n) and not (list[j - 1] < list[j]) do Inc(j);
    end
    else
    begin                                      // non-decreasing
      desc := False;
      Inc(j);
      while (j < n) and not (list[j] < list[j - 1]) do Inc(j);
      if (j < n) and not (list[i] < list[j - 1]) then
      begin                                    // only equal keys, then down
        desc := True;
        while (j < n) and not (list[j - 1] < list[j]) do Inc(j);
      end;
    end;
    len := j - i;
    if (i = 0) and ((not desc) or (len >= MINRUN)) then firstEnd := j - 1;
    if len >= MINRUN then
    begin
      if nb >= maxb then begin bail := True; Break; end;
      if desc then ReverseRange(list, i, j - 1);   // not stable: equal keys too
      bs[nb] := i; bsorted[nb] := True; Inc(nb);
      open := False;
      i := j;
      Continue;
    end;
    if not open then
    begin
      if nb >= maxb then begin bail := True; Break; end;
      bs[nb] := i; bsorted[nb] := False; Inc(nb);
      open := True;
    end;
    // inside an unsorted stretch: test windows of 16 items without branches.
    // A run of >= MINRUN (= 2*16) items always fills a whole window, which
    // then has no descents (ascending) or no ascents (descending).
    w := j;
    while True do
    begin
      if w + 16 > n then begin w := n; Break; end;
      if unsortedTotal + (w - i) > n div 4 then begin bail := True; Break; end;
      dn := 0; up := 0;
      for k := 0 to 14 do
      begin
        Inc(dn, Ord(list[w + k + 1] < list[w + k]));
        Inc(up, Ord(list[w + k] < list[w + k + 1]));
      end;
      if dn = 0 then
      begin
        while (w > j) and not (list[w] < list[w - 1]) do Dec(w);
        Break;
      end;
      if up = 0 then
      begin
        while (w > j) and not (list[w - 1] < list[w]) do Dec(w);
        Break;
      end;
      Inc(w, 16);
    end;
    if bail then Break;
    Inc(unsortedTotal, w - i);
    if unsortedTotal > n div 4 then begin bail := True; Break; end;
    i := w;
  end;

  if bail then
  begin
    Result := False;
    Exit;
  end;
  bs[nb] := n;
  if (nb = 1) and bsorted[0] then Exit;        // one run: already sorted

  // 2) sort the unsorted blocks with the quick sort core
  for k := 0 to nb - 1 do
    if not bsorted[k] then
      SortRange(list, bs[k], bs[k + 1] - 1, bs[k]);

  // 3) merge neighbouring blocks, always the pair with the smallest size
  while nb > 1 do
  begin
    best := 0; bl := bs[2] - bs[0];
    for k := 1 to nb - 2 do
    begin
      sz := bs[k + 2] - bs[k];
      if sz < bl then begin bl := sz; best := k; end;
    end;
    MergeRuns(list, bs[best], bs[best + 1] - bs[best], bs[best + 2] - bs[best + 1], buf);
    for k := best + 1 to nb - 1 do bs[k] := bs[k + 1];
    Dec(nb);
  end;
end;

procedure PrefixPivotSort(var list: array of TItem);
var
  n, firstEnd: Integer;
begin
  n := Length(list);
  if n < 2 then Exit;
  if n < 2 * MINRUN then
  begin
    SortRange(list, 0, n - 1, 0);
    Exit;
  end;
  if not SortByRuns(list, firstEnd) then
    SortRange(list, 0, n - 1, firstEnd);
end;

{$IFDEF ITEM_IS_INTEGER}
{ ---------- optional: LSD radix sort for Integer, 8 bits per pass ---------- }

procedure RadixPass(const src: array of Integer; var dst: array of Integer;
  var cnt: array of Integer; shift: Integer);
var
  i, d, sum, c: Integer;
begin
  sum := 0;
  for d := 0 to 255 do
  begin
    c := cnt[d]; cnt[d] := sum; Inc(sum, c);
  end;
  for i := 0 to High(src) do
  begin
    d := ((Cardinal(src[i]) xor $80000000) shr shift) and 255;
    dst[cnt[d]] := src[i];
    Inc(cnt[d]);
  end;
end;

procedure RadixSort(var list: array of Integer);
var
  tmp: array of Integer;
  cnt: array[0..255] of Integer;
  n, i, pass, shift: Integer;
  inTmp: Boolean;
begin
  n := Length(list);
  SetLength(tmp, n);
  inTmp := False;                              // where the current data is
  for pass := 0 to 3 do
  begin
    shift := pass * 8;
    FillChar(cnt, SizeOf(cnt), 0);
    if inTmp then
    begin
      for i := 0 to n - 1 do
        Inc(cnt[((Cardinal(tmp[i]) xor $80000000) shr shift) and 255]);
      if cnt[((Cardinal(tmp[0]) xor $80000000) shr shift) and 255] = n then Continue;
      RadixPass(tmp, list, cnt, shift);
    end
    else
    begin
      for i := 0 to n - 1 do
        Inc(cnt[((Cardinal(list[i]) xor $80000000) shr shift) and 255]);
      if cnt[((Cardinal(list[0]) xor $80000000) shr shift) and 255] = n then Continue;
      RadixPass(list, tmp, cnt, shift);
    end;
    inTmp := not inTmp;
  end;
  if inTmp then
    for i := 0 to n - 1 do list[i] := tmp[i];
end;

{ radix sort only pays on random-looking data. 256 neighbour pairs spread
  over the array: random data has ~50% descents and almost no equal pairs. }
function LooksRandom(const list: array of Integer): Boolean;
var
  k, i, n, desc, eq: Integer;
begin
  n := Length(list);
  desc := 0; eq := 0;
  for k := 0 to 255 do
  begin
    i := Integer(Int64(k) * (n - 2) div 255);
    Inc(desc, Ord(list[i + 1] < list[i]));
    Inc(eq, Ord(list[i + 1] = list[i]));
  end;
  Result := (desc >= 96) and (eq <= 8);
end;

procedure PrefixPivotSortRadix(var list: array of Integer);
var
  n, firstEnd: Integer;
begin
  n := Length(list);
  if n < 2 then Exit;
  if n < 2 * MINRUN then
  begin
    SortRange(list, 0, n - 1, 0);
    Exit;
  end;
  if SortByRuns(list, firstEnd) then Exit;
  // no structure found: random-looking data
  if (n >= 2048) and (firstEnd < n div 4) and LooksRandom(list) then
    RadixSort(list)
  else
    SortRange(list, 0, n - 1, firstEnd);
end;
{$ENDIF}

end.

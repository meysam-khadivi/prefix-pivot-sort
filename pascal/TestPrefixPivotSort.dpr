program TestPrefixPivotSort;
{ Correctness test of the final Pascal version: random arrays in 16 patterns
  (the same patterns as the C++, Rust and Go tests), every result compared
  with a simple merge sort.
  FPC:    fpc -O3 -Cr -Co TestPrefixPivotSort.dpr   (with range/overflow checks)
  Delphi: open and run (console application). }
{$APPTYPE CONSOLE}
{$IFDEF FPC}{$MODE DELPHI}{$ENDIF}
uses
  SysUtils, PrefixPivotSortUnit;

type
  TArr = array of Integer;

var
  tmpBuf: TArr;

procedure MergeSortRef(var a: TArr; lo, hi: Integer);  { sorts a[lo..hi-1] }
var
  mid, i, j, k: Integer;
begin
  if hi - lo < 2 then Exit;
  mid := (lo + hi) div 2;
  MergeSortRef(a, lo, mid);
  MergeSortRef(a, mid, hi);
  i := lo; j := mid; k := lo;
  while (i < mid) and (j < hi) do
    if a[j] < a[i] then begin tmpBuf[k] := a[j]; Inc(j); Inc(k); end
    else begin tmpBuf[k] := a[i]; Inc(i); Inc(k); end;
  while i < mid do begin tmpBuf[k] := a[i]; Inc(i); Inc(k); end;
  while j < hi do begin tmpBuf[k] := a[j]; Inc(j); Inc(k); end;
  for k := lo to hi - 1 do a[k] := tmpBuf[k];
end;

function U: Integer;
begin
  Result := Random(MaxInt);
end;

procedure MakeArray(t: Integer; var a: TArr);
var
  lim, n, m, pat, runs, rl, i, v, d, s, e, x: Integer;
  b: TArr;
begin
  if t mod 10 <> 0 then lim := 300
  else if t mod 100 <> 0 then lim := 5000
  else lim := 100000;
  n := 1 + U mod lim;
  m := 1 + U mod 100000;
  if t mod 3 = 0 then m := 1 + U mod (1 + t mod 7);
  pat := t mod 16;
  runs := 1 + U mod 20;
  rl := n div runs + 1;
  SetLength(a, n);
  for i := 0 to n - 1 do
  begin
    case pat of
      0: v := U mod m;
      1: v := i;
      2: v := n - i;
      3: if i < n div 2 then v := i else v := n - i;
      4: v := (i mod 17) * (U mod 3);
      5: begin v := i; if U mod 10 = 0 then v := v + U mod 50; end;
      6: begin
           if (i div rl) mod 2 = 1 then v := rl - i mod rl else v := i mod rl;
           if m <= 10 then v := 0;
           if m < 5 then v := v + U mod 2;
         end;
      7: v := i mod rl;
      8: begin v := i; if i >= n - n div 20 then v := U mod n; end;
      9: begin v := i; if i < n div 10 then v := U mod n; end;
      10: begin v := i; if (i div rl) mod 3 = 1 then v := U mod m; end;
      12: v := (n - i) div (1 + t mod 5);                              // descending with equal keys
      13: if i < n div 3 then v := i * 3 else v := U mod (3 * n);      // sorted prefix spanning the range
      14: if i > n - n div 3 then v := i else v := U mod n;            // random + sorted suffix
      15: if (i div rl) mod 2 = 1 then v := (rl - i mod rl) div 2 else v := (i mod rl) div 3;
    else
      begin
        if i mod rl = 0 then d := 2 else d := 1;
        v := (U mod m) div d;
      end;
    end;
    a[i] := v;
  end;
  if (pat = 11) and (n > 1) then
  begin
    SetLength(tmpBuf, n);
    MergeSortRef(a, 0, n);
    s := U mod n;
    e := s + U mod (n - s);
    if U mod 2 = 1 then
    begin
      i := s; d := e - 1;
      while i < d do begin x := a[i]; a[i] := a[d]; a[d] := x; Inc(i); Dec(d); end;
    end
    else
    begin
      b := Copy(a);
      for i := 0 to n - 1 do a[i] := b[(i + s) mod n];
    end;
  end;
  if t mod 11 = 0 then
    for i := 0 to n - 1 do a[i] := a[i] - MaxInt div 2;     // negative numbers too
  if t mod 13 = 0 then
    for i := 0 to n - 1 do if i mod 2 = 0 then a[i] := Low(Integer) + Abs(a[i] mod 7)
      else a[i] := High(Integer) - Abs(a[i] mod 7);               // extreme values
end;

var
  a, b, c, ref: TArr;
  t, i, bad, tests: Integer;
begin
  RandSeed := 1;
  tests := 300000;
  if ParamCount > 0 then tests := StrToInt(ParamStr(1));
  if ParamCount > 1 then RandSeed := StrToInt(ParamStr(2));
  bad := 0;
  for t := 0 to tests - 1 do
  begin
    MakeArray(t, a);
    ref := Copy(a);
    SetLength(tmpBuf, Length(ref));
    MergeSortRef(ref, 0, Length(ref));
    b := Copy(a);
    c := Copy(a);
    PrefixPivotSort(b);
    PrefixPivotSortRadix(c);
    for i := 0 to High(ref) do
      if (b[i] <> ref[i]) or (c[i] <> ref[i]) then
      begin
        if bad < 10 then Writeln('bad: test ', t, ' pattern ', t mod 16, ' n ', Length(ref));
        Inc(bad);
        Break;
      end;
  end;
  Writeln('tests=', tests, ' bad=', bad);
  if bad > 0 then Halt(1);
end.

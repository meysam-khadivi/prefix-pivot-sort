program BenchPrefixPivotSort;
{ Final benchmark, Pascal part (Integer). Same data and method as the C++,
  Rust and Go parts: pools of distinct inputs, algorithms interleaved, best
  of 5 rounds, nanoseconds per element, written as CSV.
  FPC:    fpc -O3 BenchPrefixPivotSort.dpr && ./BenchPrefixPivotSort results_pascal.csv
  Needs ../../pascal/PrefixPivotSortUnit.pas: fpc -O3 -Fu../../pascal ... }
{$APPTYPE CONSOLE}
{$IFDEF FPC}{$MODE DELPHI}{$ENDIF}
{$Q-}{$R-}
uses
  {$IFDEF MSWINDOWS}Windows,{$ELSE}Linux, UnixType,{$ENDIF}
  SysUtils, Generics.Collections, PrefixPivotSortUnit;

type
  TArr = array of Integer;

const
  NPAT = 11;
  PAT: array[0..NPAT - 1] of string = ('random', 'sorted', 'reversed',
    'nearly sorted (1%)', 'few distinct (4)', 'up-then-down',
    'sorted + random tail', 'sorted, big first', '3 runs (up/down/up)',
    'random head + sorted', 'reversed, equal keys');
  NALGO = 3;
  ALGO: array[0..NALGO - 1] of string = ('Prefix Pivot Sort', 'Prefix Pivot Sort + radix',
    'TArrayHelper.Sort (library)');

const
  NS_PER_S: Double = 1e9;   // typed: an untyped 1e9 would be a Single in FPC (too coarse)

function NowNs: Double;
{$IFDEF MSWINDOWS}
var
  c, f: Int64;
begin
  QueryPerformanceCounter(c); QueryPerformanceFrequency(f);
  Result := c / f * NS_PER_S;
end;
{$ELSE}
var
  ts: timespec;
begin
  clock_gettime(CLOCK_MONOTONIC, @ts);
  Result := ts.tv_sec * NS_PER_S + ts.tv_nsec;
end;
{$ENDIF}

function SMNext(var s: UInt64): UInt64;
var
  z: UInt64;
begin
  s := s + UInt64($9E3779B97F4A7C15);
  z := s;
  z := (z xor (z shr 30)) * UInt64($BF58476D1CE4E5B9);
  z := (z xor (z shr 27)) * UInt64($94D049BB133111EB);
  Result := z xor (z shr 31);
end;

procedure Pattern(k: Integer; n, copyNo: Int64; var a: TArr; ofs: Integer);
var
  s: UInt64;
  i, t, v: Int64;
  x, y: Integer;
  tmp: Integer;
begin
  s := UInt64(1000 + k + 1000003 * copyNo);
  for i := 0 to n - 1 do
  begin
    case k of
      0: v := Int64(SMNext(s) mod 2000000000);
      2: v := n - i;
      4: v := Int64(SMNext(s) mod 4);
      5: if i < n div 2 then v := i else v := n - i;
      7: v := i + 1;
      8: if i < n div 3 then v := i
         else if i < 2 * (n div 3) then v := n - i
         else v := i - n div 2;
      9: if i < n div 10 then v := Int64(SMNext(s) mod UInt64(n)) else v := i;
      10: v := (n - i) div 4;
    else
      v := i;                                  // 1, 3, 6
    end;
    a[ofs + i] := Integer(v);
  end;
  if k = 3 then
    for t := 0 to n div 100 do
    begin
      x := Integer(SMNext(s) mod UInt64(n));
      y := Integer(SMNext(s) mod UInt64(n));
      tmp := a[ofs + x]; a[ofs + x] := a[ofs + y]; a[ofs + y] := tmp;
    end;
  if k = 6 then
    for i := n - n div 20 to n - 1 do a[ofs + i] := Integer(SMNext(s) mod UInt64(n));
  if k = 7 then a[ofs] := Integer(n + 5);
end;

procedure RunAlgo(al: Integer; var a: TArr);
begin
  case al of
    0: PrefixPivotSort(a);
    1: PrefixPivotSortRadix(a);
  else
    TArrayHelper<Integer>.Sort(a);
  end;
end;

var
  outf: TextFile;
  sizes: array[0..2] of Integer = (1000, 100000, 1000000);
  si, k, al, p, r, rep, i, n, pool, reps: Integer;
  src: TArr;
  work: array of TArr;
  best: array[0..NALGO - 1] of Double;
  tot, t0: Double;
  ok, skipLib: Boolean;
  lib1000: array[0..NPAT - 1] of Double;
begin
  FormatSettings.DecimalSeparator := '.';
  AssignFile(outf, ParamStr(1));
  Rewrite(outf);
  Writeln(outf, 'lang,compiler,type,n,pattern,algo,ns_per_element');
  for si := 0 to 2 do
  begin
    n := sizes[si];
    for k := 0 to NPAT - 1 do
    begin
      pool := 2000000 div n; if pool > 64 then pool := 64; if pool < 1 then pool := 1;
      reps := 2000000 div (n * pool); if reps < 1 then reps := 1;
      SetLength(src, n * pool);
      for p := 0 to pool - 1 do Pattern(k, n, p, src, p * n);
      SetLength(work, pool);
      for p := 0 to pool - 1 do SetLength(work[p], n);
      for al := 0 to NALGO - 1 do best[al] := 1e300;
      // the library sort is a plain quick sort that goes quadratic on some
      // patterns (e.g. up-then-down): skip it at larger n where it was
      // already more than 3x slower than on random data at n = 1000
      skipLib := (n > 1000) and (lib1000[k] > 3 * lib1000[0]);
      // correctness first
      for al := 0 to NALGO - 1 do
      begin
        if (al = NALGO - 1) and skipLib then Continue;
        for i := 0 to n - 1 do work[0][i] := src[i];
        RunAlgo(al, work[0]);
        ok := True;
        for i := 1 to n - 1 do if work[0][i] < work[0][i - 1] then ok := False;
        if not ok then Writeln('WRONG ', ALGO[al], ' ', n, ' ', PAT[k]);
      end;
      for r := 1 to 5 do
        for al := 0 to NALGO - 1 do
        begin
          if (al = NALGO - 1) and skipLib then Continue;
          tot := 0;
          for rep := 1 to reps do
          begin
            for p := 0 to pool - 1 do Move(src[p * n], work[p][0], n * SizeOf(Integer));
            t0 := NowNs;
            for p := 0 to pool - 1 do RunAlgo(al, work[p]);
            tot := tot + (NowNs - t0);
          end;
          tot := tot / (Int64(reps) * pool * n);
          if tot < best[al] then best[al] := tot;
        end;
      if n = 1000 then lib1000[k] := best[NALGO - 1];
      for al := 0 to NALGO - 1 do
        if (al = NALGO - 1) and skipLib then
          Writeln(outf, Format('Pascal,fpc,int32,%d,"%s",%s,', [n, PAT[k], ALGO[al]]))
        else
          Writeln(outf, Format('Pascal,fpc,int32,%d,"%s",%s,%.3f', [n, PAT[k], ALGO[al], best[al]]));
      Flush(outf);
      Writeln(ErrOutput, 'pascal n=', n, ' ', PAT[k], ' done');
    end;
  end;
  CloseFile(outf);
end.

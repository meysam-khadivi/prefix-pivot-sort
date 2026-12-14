Procedure Change(var list: array of integer; i: integer; j: integer);
var
  t, temp: integer;
begin
  temp := list[i];
  list[i] := list[j];
  list[j] := temp;
end;

procedure ApadanaSort(var list:array of integer; const min: integer; const max: integer);
begin
  if (min < max) then
    Apadana(list, min, max, min);
end;

procedure Apadana(var list: array of integer; const min: integer; const max: integer; const header: integer);
var
  p, num, i, j: integer;
begin
  if (header < min) then
    p := min
  else
    p := header;
  while (p < max) and (list[p] <= list[p + 1]) do
    inc(p);
  if (p < max) then
  begin
    i := p; j := max + 1; num := list[i];
    repeat
      repeat inc(i); until (i > max) or (num < list[i]);
      repeat dec(j); until (num > list[j]);
      if (i < j) then Change(list, i, j);
    until (i > j);
    change(list, p, j);
    if (min < j - 1) then Apadana(list, min, j - 1, p - 1);
    if (j + 1 < max) then Apadana(list, j + 1, max, j + 1);
  end;
end;

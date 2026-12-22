// std: c++23
struct S { operator int(this const S &); };
int f(S s) {
  if (s) return s;
  return int(s);
}

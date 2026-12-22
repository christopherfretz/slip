struct S {};
S operator+(S, S);
void f(int);
void g(int a, S s) {
  if (a) f(1); else f(2);
  if (a) f(a + 3);
  s + S{};
  do f(4); while (a);
}

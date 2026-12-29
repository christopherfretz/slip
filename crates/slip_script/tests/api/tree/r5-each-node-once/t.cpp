template <class T> struct S : T { S(int a) : T(a), m{a} {} int m; };
int f(int a, int b = 2) {
  for (int i = 0; i < a; ++i)
    if (i % 2 == 0) { b += f(i, (a)); } else return -b;
  return [&](int x) { return x * b; }(3);
}

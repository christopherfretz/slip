// std: c++23
int g(int);
int h(int, int);

struct S {
  int a;
  int b;
  S() : b(2), a(1) {}
  S m1() const { return *this; }
  int m2(this const S& self, int k) { return self.a + k; }
};

int first_fn() { return h(g(10), g(20)); }
int second_fn(S s) { return s.m1().m2(30); }

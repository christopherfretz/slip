constexpr int pure1(int x) { return x + 1; }
[[gnu::const]] int k1(int);
struct S { S(); S(const S&); ~S(); operator int() const; int m; }; struct Q { int a; };
void t1(int); void t2(S); void t3(const S&); void t4(Q);
volatile int v; int a; S s; Q q;
void f() {
  t1(pure1(1)); t1(k1(1)); t1(v); t1(a); t1((a = 1, 2)); t1((a, 2));
  auto l = [] { a = 1; };
  t1(sizeof(a = 1));
  int* p = new int; delete p;
  t2(s); t3(s); t1(s); t4(q); t1(({ 1; }));
  t1(*p); t1(a ? a : 1); t1(s.m);
}
template<class T> void g(T t) { t1(t); t1(a); }

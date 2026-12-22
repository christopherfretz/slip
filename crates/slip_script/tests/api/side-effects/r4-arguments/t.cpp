constexpr int pure(int x) { return x + 1; }
[[gnu::const]] int declared_const(int);
struct Copied { Copied(); Copied(const Copied&); ~Copied(); operator int() const; int m; };
struct Plain { int a; };
void take(int);
void take_copied(Copied);
void take_ref(const Copied&);
void take_plain(Plain);
template <class F> void take_any(F) {}
volatile int v;
int a;
Copied c;
Plain p;
void f(int* q) {
  take(a);
  take(a ? a : 1);
  take(c.m);
  take(*q);
  take((a, 2));
  take(sizeof(a = 1));
  take_plain(p);
  take_ref(c);
  take_any([] { a = 1; });
  take(declared_const(1));
  take(pure(1));
  take(v);
  take((a = 1, 2));
  take(a++);
  take_any(new int);
  take_copied(c);
  take(c);
}

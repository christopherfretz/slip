constexpr int f(int v) { return v; }
template <int N> struct A { int a[N]; };
decltype(f(1)) d1 = 2;
int ar[f(2)];
A<f(3)> a3;
struct B { int w : f(4); };

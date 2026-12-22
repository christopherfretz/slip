struct S { int m; int& r(); void w() { m = 1; ++(m); (void)this->m; } }; void byref(int&); void byval(int); void bycref(const int&);
void f(bool c, int a, int b, S s, int* p) {
  (c ? a : (0, b)) = 1; ++(a); byref((a, b)); byval((a, b)); (void)&(c ? a : b); bycref(c ? a : 2); a += (b); (s).m = (a); int& q = (c ? a : b); int v = (a, b);
  auto l = [&a, b] { a = b; }; sizeof(a); static_cast<void>(a); (a, b); s.r() = 2; *p = a; p[a] = b; return (void)(c ? throw 1 : a); }
template<class T> void t(T x, int y) { (y ? x : (x, x)) = y; byref((y)); x.k = y; ++x; }
int arr[(3, 4) + 1 > 0 ? 2 : 3]; decltype((arr[0], 1)) dd; template<int N> struct I {}; I<(true ? 1 : 2)> ii;

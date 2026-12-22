struct S { int m; };
void g(...);
int plain;
auto never();
template <class T>
void pattern(T t, S s, const T& cr, typename T::type w) {
  auto l = t;
  auto k = 1;
  auto& lr = t;
  auto (*fp)(int) = t;
  auto arr = &s;
  ::g(t, t.x, s.m, cr, w, l, k, lr, fp, arr, T::value, sizeof(T), plain, t + 1);
}

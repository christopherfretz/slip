template <class Q> using UQ = __typeof_unqual__(Q);
template <class T> constexpr int f() {
#ifdef B
  using A = int[({ struct L { UQ<T> m; }; __is_assignable(L&, const L&) ? 2 : 1; })];
#else
  using A = int[({ struct L { T m; }; __is_assignable(L&, const L&) ? 2 : 1; })];
#endif
  return sizeof(A) / sizeof(int);
}
#ifdef B
static_assert(f<const int>() == 2);
#else
static_assert(f<const int>() == 1);
#endif

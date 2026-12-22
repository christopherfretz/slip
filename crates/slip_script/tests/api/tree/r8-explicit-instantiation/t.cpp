template <class T> struct S { T m; };
template struct S<int>;
extern template struct S<long>;
template <int N> int f(int a) { return a + N; }
template int f<3 * 4>(int);

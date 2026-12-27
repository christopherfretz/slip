constexpr int f();
template <class T> struct X { static int m; };
template <class T> int X<T>::m = f();
template struct X<int>;
constexpr int f() { return 7; }
template struct X<long>;

int f();
template <class T> struct X { static int m; };
template <> int X<int>::m = f();

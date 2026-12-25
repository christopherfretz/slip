template <class T> static T f(T a) { return a; }
struct X { template <class T> X(T a) : m(a) {} template <class T> operator T(); int m; };
template <int N> constexpr int v = N + 1;
template <class T> using A = T *;

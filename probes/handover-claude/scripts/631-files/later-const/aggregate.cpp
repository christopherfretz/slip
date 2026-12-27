extern const int k;
struct A { int a, b; };
template <class T> struct X { static A m; };
template <class T> A X<T>::m = {k, 1};
template struct X<int>;
extern const int k = 7;
template struct X<long>;

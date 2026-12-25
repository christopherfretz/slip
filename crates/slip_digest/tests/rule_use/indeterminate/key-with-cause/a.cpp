// std: c++26
using info = decltype(^^int);
template <info V> struct A;
int f(A<info{}> *);
int use() { return f(nullptr); }

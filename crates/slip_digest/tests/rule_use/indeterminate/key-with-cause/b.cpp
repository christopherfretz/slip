// std: c++26
using info = decltype(^^int);
template <info V> struct A;
int g(A<info{}> *);
int use() { return g(nullptr); }

int g(int);
template <class T> struct S { explicit(sizeof(T) == 8) S(T) { g(1); } };

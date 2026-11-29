int g(int);
template <class T> struct S { explicit(sizeof(T) == 4) S(T) { g(1); } };

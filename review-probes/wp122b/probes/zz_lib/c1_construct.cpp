struct X { X(int); };
template<class T> auto g(T t) -> decltype(T(t));
#ifdef B
struct Y {};
#endif
template<class T> auto g(T t) -> decltype(T(t)) { return T(t); }

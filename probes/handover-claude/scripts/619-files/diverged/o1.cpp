namespace kit {
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class T, bool = is_empty<T>::value || sizeof(pick((T *)0)) == 1> struct H { int h; };
}
struct X { int v; };
char pick(const void *);
kit::H<0, X> *a;
kit::H<0, X> *b;
char pick(void *);

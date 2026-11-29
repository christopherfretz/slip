template <class T> using U = __typeof_unqual__(T);
#ifdef SUGAR_FIRST
template <class T> void g2(T, _BitInt(8 + __is_same(U<T>, int)));
template <class T> void g1(T, _BitInt(8 + __is_same(T, int)));
#else
template <class T> void g1(T, _BitInt(8 + __is_same(T, int)));
template <class T> void g2(T, _BitInt(8 + __is_same(U<T>, int)));
#endif
#ifdef SUGAR_FIRST
static_assert(__is_same(decltype(&g1<const int>), void (*)(const int, _BitInt(9))));
static_assert(__is_same(decltype(&g2<const int>), void (*)(const int, _BitInt(9))));
#else
static_assert(__is_same(decltype(&g1<const int>), void (*)(const int, _BitInt(8))));
static_assert(__is_same(decltype(&g2<const int>), void (*)(const int, _BitInt(8))));
#endif

template <class T> struct G { using t = __typeof_unqual__(T); };
static_assert(__is_same(G<const volatile int>::t, int));
template <class T, class U> struct Pa { static constexpr int v = 0; };
template <class T> struct Pa<T, const __typeof_unqual__(T)> { static constexpr int v = 2; };
static_assert(Pa<volatile int, const int>::v == 2);

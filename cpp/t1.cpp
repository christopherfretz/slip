template <class T> struct X { static constexpr int v = 0; };
template <> struct X<__typeof_unqual__(_Atomic int)> { static constexpr int v = 1; };
static_assert(X<int>::v == 1);

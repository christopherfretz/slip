template <bool> struct X { static constexpr int v = 0; };
template <> struct X<__is_same(__typeof_unqual__(_Atomic int), int)> { static constexpr int v = 1; };
static_assert(X<true>::v == 1);
int a = sizeof(__typeof_unqual__(_Atomic int));

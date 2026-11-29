using AU = __typeof_unqual__(_Atomic int);
template <class T> struct X { static constexpr int v = 0; };
template <> struct X<AU>;
template <> struct X<_Atomic int> { static constexpr int v = 1; };
static_assert(X<_Atomic int>::v == 1);
static_assert(!__is_complete_type(X<int>));
template <class T> struct Y { T m; };
template struct Y<_Atomic int>;
extern template struct Y<AU>;

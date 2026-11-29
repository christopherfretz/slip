_Atomic int a;
auto b = a;
static_assert(__is_same(decltype(b), int));
template <class T> constexpr int f(T) { return __is_same(T, int); }
static_assert(f(a) == 1);
static_assert(__is_same(decltype(+a), int));
static_assert(__is_same(__remove_cv(_Atomic int), _Atomic int));
static_assert(__is_same(__decay(_Atomic int), _Atomic int));

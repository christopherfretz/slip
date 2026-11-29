using AU = __typeof_unqual__(_Atomic int);
void h(const _Atomic int *);
void h(const AU *);
static_assert(__is_same(decltype(static_cast<void (*)(const int *)>(&h)), void (*)(const int *)));
static_assert(__is_same(decltype(static_cast<void (*)(const _Atomic int *)>(&h)), void (*)(const _Atomic int *)));
template <class T> struct Y { T m; };
extern template struct Y<AU>;
template <class T> struct X { static int s; };
template <class T> int X<T>::s = 0;
template <> int X<AU>::s = 5;
template <class T> struct O { template <class V> struct I { static constexpr int v = 0; }; };
template <> template <> struct O<int>::I<AU> { static constexpr int v = 1; };
static_assert(O<int>::I<int>::v == 1 && O<int>::I<_Atomic int>::v == 0);
int main() { return X<int>::s; }

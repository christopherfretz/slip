// K1 (non-dependent _Atomic) in explicit specialisation / instantiation heads; clang 19 needs the alias
using AU = __typeof_unqual__(_Atomic int);
template <class T> struct X { static constexpr int v = 0; };
template <> struct X<AU> { static constexpr int v = 1; };
static_assert(X<int>::v == 1);
static_assert(X<_Atomic int>::v == 0);

template <class T> constexpr int vt = 0;
template <> constexpr int vt<AU> = 1;
static_assert(vt<int> == 1 && vt<_Atomic int> == 0);

template <class T> int f() { return 0; }
template <> int f<AU>() { return 1; }

template <class T> struct Y { T m; };
template struct Y<AU>;

struct P { char a[3]; };
using AP = __typeof_unqual__(_Atomic P);
struct alignas(AP) SA { char c; };
static_assert(alignof(SA) == 1);
struct alignas(_Atomic P) SB { char c; };
static_assert(alignof(SB) == 4);
struct SM { alignas(AP) char c; char d; };
static_assert(sizeof(SM) == 2);

void nx() noexcept(__is_same(AU, int));
static_assert(noexcept(nx()));

struct E { explicit(__is_same(AU, int)) E(int); };
static_assert(!__is_convertible(int, E));

template <class T> struct Z;
template <> struct Z<int> { static constexpr int w = 1; };
template <> struct Z<_Atomic int> { static constexpr int w = 2; };
struct D : Z<int>, Z<_Atomic int> { using Z<AU>::w; };
static_assert(D::w == 1);

struct Conv { operator AU() const; };
static_assert(__is_same(decltype(Conv().operator int()), int));

template <class T> struct Fr { static int g(); };
class Priv { static constexpr int k = 1; friend struct Fr<AU>; };
template <> int Fr<int>::g() { return Priv::k; }

// Proofs for the wrong-equal probes without their own static_asserts.
// Built twice: -DB (side B spellings) and without (side A); each asserts its own side's meaning.
#ifdef B
#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))
#define UW unsigned _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))
#define N 9
#define SZ 2
#else
#define W _BitInt(8)
#define UW unsigned _BitInt(8)
#define N 8
#define SZ 1
#endif
// d09c
auto l = [](W x) {};
static_assert(__is_same(decltype(&decltype(l)::operator()), void (decltype(l)::*)(_BitInt(N)) const));
// d10b
void (*fp)(W);
static_assert(__is_same(decltype(fp), void (*)(_BitInt(N))));
// d13
template <class T> struct G { G(int); };
G(int) -> G<W>;
G g(0);
static_assert(__is_same(decltype(g), G<_BitInt(N)>));
// e04
template <class T> struct P { W m; };
static_assert(sizeof(P<int>) == SZ);
// e05
int f() { return sizeof((W)0); }
constexpr int f2() { return sizeof((W)0); }
static_assert(f2() == SZ);
// e08
UW u = 0;
static_assert(__is_same(decltype(u), unsigned _BitInt(N)));

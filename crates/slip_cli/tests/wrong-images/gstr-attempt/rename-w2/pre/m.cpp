void check(bool, const char *);
#define CHECK(e) check((e), #e)
struct S { using type = int; int v; };
struct B { using type = int; int v; };
struct D : B {};
const S k{2};
namespace m { int renamed(long x) { return int(x); } int renamed(const B &) { return 0; } }
using namespace m;
template <class T> typename T::type f(T s) { return s.v + 1; }
void t() { CHECK(f(k)==3); }
int u() { return renamed(1) + renamed(D()); }

void check(bool, const char *);
#define CHECK(e) check((e), #e)
struct S { using type = int; int v; };
const S k{2};
namespace m { int renamed(long x) { return int(x); } }
using namespace m;
template <class T> typename T::type f(T s) { return s.v + 1; }
void t() { CHECK(f(k)==3); }
int u() { return renamed(1); }

struct S { using type = int; };
struct D : S {};
namespace m { int renamed(long); int renamed(const S &); }
using namespace m;
template <class T> typename T::type f(T);
int u() { return renamed(1) + renamed(D()); }

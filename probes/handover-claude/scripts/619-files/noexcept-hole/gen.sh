d=$1; mkdir -p $d/dep; 
cat > $d/dep/dep.h <<'H'
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int fx();
namespace acme { int hit(const K<int> &); }
template <class T, class U> concept Is = true;
template <class T> concept C = requires (T t) { { fx() } noexcept -> Is<decltype(hit(t))>; };
H
cat > $d/m.cpp <<'H'
#include "dep/dep.h"
namespace legacy { struct E { }; }
static_assert(!C<legacy::E>);
int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }
H

#include "dep.h"
namespace legacy { struct E { }; }
template <class T> concept C = requires (T t) { alignof(typename St<int(T)>::t); hit(t); };
constexpr bool r = C<legacy::E>;
int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }

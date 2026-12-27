#include <utility>
namespace dep { struct Ref { const char *p; unsigned long n; Ref(); }; }
namespace NS { struct Loc { unsigned id = 0; }; 
template <class T> requires (sizeof(T) > 1) int cf(T) { return 1; }
template <class T, typename T::type N> int nt(T) { return N; }
struct Ty { using type = int; }; }
int f() { std::pair<NS::Loc, dep::Ref> p; return p.first.id + NS::cf(3) + NS::nt<NS::Ty, 4>(NS::Ty{}); }

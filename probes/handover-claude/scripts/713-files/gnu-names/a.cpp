#include <utility>
namespace dep { struct Ref { const char *p = nullptr; unsigned long n = 0; }; }
namespace NS { struct Loc { unsigned id = 0; }; }
int f() { std::pair<NS::Loc, dep::Ref> p; return p.first.id; }

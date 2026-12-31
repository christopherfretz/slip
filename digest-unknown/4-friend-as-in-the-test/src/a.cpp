#include "dep/dep.h"
namespace legacy { int h1() { return 3; } }
// apart
// apart
namespace legacy { inline auto friend_kept = [] { int h1(); struct L { friend int h1(); int v = 4; }; return L().v + h1(); }; }
namespace legacy { int h2() { return 3; } }
// apart
// apart
namespace legacy { inline auto holder_kept = [] { int h2(); struct L { friend int h2(); int v = 4; }; return L().v + h2(); }; }
namespace legacy { inline auto closure_kept = [] { return 4; }; }
// apart
// apart
namespace legacy { struct C { friend decltype(closure_kept); int v = 3; }; }
// apart
// apart
namespace legacy { inline auto make = [] { struct M { int v = 4; }; return M(); }; }
// apart
// apart
namespace legacy { struct Kept { friend decltype(make()); int v = 3; }; }
int main() { return legacy::friend_kept() + legacy::holder_kept() + legacy::closure_kept() + legacy::C().v + legacy::make().v + legacy::Kept().v; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }

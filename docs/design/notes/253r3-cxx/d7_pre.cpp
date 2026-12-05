// qualified use through a root alias found as a prefix (no directive): Q::v with Q = AL (e2's shape, qualified target)
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace legacy { namespace AL = ::x; }   // DEP
namespace legacy { namespace Q = legacy::AL; inline int g() { return Q::v; } }
int main() { return legacy::g(); }

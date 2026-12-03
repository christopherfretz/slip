// the target name reaches a root alias through a using-directive inside the root (DEP, stays); holder moves.
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace P { namespace AL = ::x; } using namespace P; }   // DEP
namespace legacy { using namespace AL; inline int g() { return v; } }
int main() { return legacy::g(); }

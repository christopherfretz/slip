// a using-declarator dead as written through a root alias (WA-E's twin for shadows); a variable through its shadow.
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }   // DEP
namespace legacy { using AL::v; inline int g() { return v; } }
int main() { return legacy::g(); }

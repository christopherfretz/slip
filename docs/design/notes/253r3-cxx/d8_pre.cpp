// block-scope directive in a moving function, target through a staying root alias.
namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }   // DEP
namespace legacy { inline int g() { using namespace AL; return v; } }
int main() { return legacy::g(); }

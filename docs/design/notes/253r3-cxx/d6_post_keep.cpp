namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { inline namespace v1 { namespace AL = ::x; } }   // DEP
namespace acme { using namespace AL; inline int g() { return v; } }
int main() { return acme::g(); }

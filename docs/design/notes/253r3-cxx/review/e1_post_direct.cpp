namespace x { inline int v = 1; }
namespace y { inline int v = 2; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
namespace acme { using namespace AL; inline int g() { return x::v; } }
int main() { return acme::g(); }

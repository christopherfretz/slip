namespace x { namespace { int v = 1; } }
namespace legacy { using namespace x; }
namespace acme { inline int g() { return x::v; } }
int main() { return acme::g(); }

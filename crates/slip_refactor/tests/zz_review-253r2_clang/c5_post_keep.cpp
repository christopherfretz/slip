namespace x { inline int v = 5; }
namespace A2 { using namespace x; }
namespace legacy { namespace AL = ::A2; using namespace AL; }
namespace acme { inline int g() { return v; } }
int main() { return acme::g(); }

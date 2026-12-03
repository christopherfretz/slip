namespace x { inline int v = 3; }
namespace legacy { inline namespace v1 { using namespace ::x; } }
namespace acme { inline int g() { return x::v; } }
int main() { return acme::g(); }

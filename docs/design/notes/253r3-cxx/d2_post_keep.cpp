namespace x { inline int v = 1; }
namespace AL = ::x;
namespace acme { using namespace AL; inline int g() { return v; } }
int main() { return acme::g(); }

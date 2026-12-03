namespace x { inline int v = 1; }
namespace acme { using namespace x; inline int g() { return v; } }
int main() { return acme::g(); }

int v = 9;
namespace legacy { namespace a { inline int v = 1; } }
namespace acme { namespace a { inline int w = 2; } }
namespace acme { using namespace acme::a; inline int g() { return legacy::a::v * 10 + acme::a::w; } }
int main() { return acme::g(); }

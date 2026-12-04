namespace x { inline int f(int) { return 1; } }
namespace y { inline int f(int) { return 2; } }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
namespace acme { using namespace AL; inline int g() { return f(1); } }
int main() { return acme::g(); }

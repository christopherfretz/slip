namespace x { inline int v = 1; struct T { int k = 1; }; }
namespace A2 { using namespace x; }
namespace legacy { using namespace A2; }
namespace acme { inline int g() { return x::v; } inline int h() { x::T t; return t.k; } }
int main() { return acme::g() + acme::h(); }

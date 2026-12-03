namespace x { inline int v = 1; struct T { int k = 1; }; }
namespace A2 { using namespace x; }
namespace legacy { using namespace A2; }
namespace acme { inline int g() { return v; } inline int h() { T t; return t.k; } }
int main() { return acme::g() + acme::h(); }

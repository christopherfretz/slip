namespace x { inline int v = 1; struct T { int k = 1; }; }
namespace A2 { using namespace x; }
namespace acme { using namespace A2; inline int mv() { return 0; } }
namespace legacy { inline int g() { return x::v; } inline int h() { x::T t; return t.k; } }
int main() { return legacy::g() + legacy::h() + acme::mv(); }

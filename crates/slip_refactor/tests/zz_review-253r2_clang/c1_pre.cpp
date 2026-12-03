namespace x { inline int v = 1; struct T { int k = 1; }; }
namespace A2 { using namespace x; }
namespace A3 { using namespace A2; }
namespace legacy { using namespace A3; }
namespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }
int main() { return legacy::g() + legacy::h(); }

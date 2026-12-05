// a using-declaration whose declarator is `split` (its overloads are on two sides); a call through its shadow.
namespace legacy { namespace a { inline int f(int) { return 1; } } }                 // DEP (stays)
namespace legacy { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1); } }
int main() { return legacy::g(); }

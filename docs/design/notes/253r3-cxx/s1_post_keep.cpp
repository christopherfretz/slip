// the declarator has no proposal (split); `f(1)` kept. Compiles, binds f(long).
namespace legacy { namespace a { inline int f(int) { return 1; } } }                 // DEP (stays)
namespace acme { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1); } }
int main() { return acme::g(); }

// `f()` kept: compiles and declares a new acme::f, which nothing defines (the link fails; clang -c accepts it).
namespace legacy { inline int f() { return 1; } }
namespace acme { inline int g() { int f(); return f(); } }
int main() { return acme::g(); }

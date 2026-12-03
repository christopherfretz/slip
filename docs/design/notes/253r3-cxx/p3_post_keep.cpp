// `f()` kept (need of the friend redeclaration's lexical side M): silent rebind to ::f.
inline int f() { return 9; }
namespace legacy { inline int f() { return 1; } }
namespace acme { struct C { friend int legacy::f(); }; inline int g() { return f(); } }
int main() { return acme::g(); }

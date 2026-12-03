namespace acme { namespace a { int f(); } }
namespace acme { int a::f() { return 5; } inline int g() { return a::f(); } }
int main() { return acme::g(); }

// declarators rerooted; T and f kept: right.
namespace acme { namespace a { struct T { int k = 3; }; inline int f() { return 4; } } }
namespace client { using acme::a::T; using acme::a::f; inline int g() { T t; return t.k + f(); } }
int main() { return client::g(); }

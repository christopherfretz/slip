// the common shape: a using-declaration outside the root naming a mover; names through its shadow.
namespace legacy { namespace a { struct T { int k = 3; }; inline int f() { return 4; } } }
namespace client { using legacy::a::T; using legacy::a::f; inline int g() { T t; return t.k + f(); } }
int main() { return client::g(); }

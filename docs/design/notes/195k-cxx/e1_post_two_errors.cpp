// Error attribution: each new error lies inside the extent of one namespace-scope declaration of P.
namespace acme { struct A {}; }                       // M
namespace acme { int k1() { legacy::A a; return 0; } }   // row kept by a wrong proposal: error in k1
namespace acme { int k2() { return 0; } }             // untouched
namespace acme { int k3() { legacy::A b; return 0; } }   // error in k3
int main() {}

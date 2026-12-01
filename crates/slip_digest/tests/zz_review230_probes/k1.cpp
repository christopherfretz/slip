extern "C" { namespace A { __attribute__((internal_linkage)) void f() {} } namespace B { __attribute__((internal_linkage)) void f() {} } }
void k1_use() { A::f(); B::f(); }

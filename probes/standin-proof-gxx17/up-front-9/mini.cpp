template<int> void f() {}
template void f<0>();
void g() { f<0>(); }

namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct B { int v; };
namespace n1 { struct D1 : B {}; } namespace n2 { struct D2 : B {}; }
bool operator==(B, B) { return true; }
template <class... T> void sink(T...) {}
template <class... T> void pe(T... x) { sink((x == x)...); }
template void pe<n1::D1, n2::D2>(n1::D1, n2::D2);

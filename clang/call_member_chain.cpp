namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct Q { Q operator()(int) const { return *this; } Q f(int) const { return *this; } };
template <class T> void fm(T x) { x.f(1)(2); x.f(3)(4)(5); }
template void fm<Q>(Q);

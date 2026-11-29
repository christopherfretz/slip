namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct Q { Q operator()(int) const { return *this; } };
template <class T> void fp(T t) { (t)(1)(2); ((t))(3); }
template void fp<Q>(Q);

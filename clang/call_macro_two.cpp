namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct Q { Q operator()(int) const { return *this; } };
#define TWICE(f, x) f(x)(x)
#define INVOKE(f) f(1)
#define CALLP(f, a) (f)(a)
template <class T> void fq(T t) { TWICE(t, 1); INVOKE(t); INVOKE(t)(2); CALLP(t, 3); TWICE(INVOKE(t), 4); }
template void fq<Q>(Q);

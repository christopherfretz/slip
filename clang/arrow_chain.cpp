namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct P2 { lib::A a; lib::A* operator->() { return &a; } };
struct P1 { P2 p; P2& operator->() { return p; } };
template <class T> int ar(T t) { return t->v; }
int ar1 = ar(P1{});
lib::A gA{};
int ar2 = ar(&gA);

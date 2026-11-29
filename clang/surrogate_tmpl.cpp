namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
bool fn(lib::A) { return true; }
struct S { using F = bool (*)(lib::A); operator F() const { return fn; } };
template <class T> bool sc(T s) { return s(lib::A{}); }
bool s1 = sc(S{});
bool s2 = S{}(lib::A{});

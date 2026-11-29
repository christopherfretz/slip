namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
template <class T> bool d(T a, bool b = [](auto x) { return x == x; }(T{})) { return b; }
bool d1 = d(lib::A{});

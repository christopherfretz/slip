namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct Q { bool operator()(int a = 1, int b = 2) const { return a == b; } };
template <class T> bool fd(T t) { return t() && t(3) && t(4, 5); }
bool d1 = fd(Q{});

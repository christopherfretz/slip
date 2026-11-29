namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct St { static bool operator()(int) { return true; } };
template <class T> bool fs(T t) { return t(1); }
bool st1 = fs(St{});
bool st2 = St{}(2);

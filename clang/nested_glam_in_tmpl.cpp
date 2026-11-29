namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
template <class T> bool f(T t) { auto g = [](auto x) { return [](auto y) { return y == y; }(x); }; return g(t); }
bool b = f(lib::A{});

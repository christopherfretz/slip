namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
auto g = [](auto x) { return [x](auto y) { return [&](auto z) { return x == y && y == z; }(y); }(x); };
bool b = g(lib::A{});

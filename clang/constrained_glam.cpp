namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
auto cg = [](auto x) requires requires { x == x; } { return x == x; };
bool cg1 = cg(lib::A{});

namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
bool nd(bool b = [](auto x) { return x == x; }(lib::A{})) { return b; }
bool n1 = nd();

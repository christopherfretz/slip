namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
auto rec = [](auto self, auto x, int n) -> bool { return n == 0 ? x == x : self(self, x, n - 1); };
bool r1 = rec(rec, lib::A{}, 3);

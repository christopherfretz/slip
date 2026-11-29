namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
template <class... T> auto fe(T... x) { return (x + ...); }
int fe1 = fe(lib::e1, lib::e2, lib::e1);
int fe2 = fe(lib::e1);

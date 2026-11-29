namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct Q { bool operator()(int) const { return true; } };
struct R { bool operator()(int) const { return true; } };
template <class... T> bool fpk(T... t) { return (t(1) && ...); }
bool p1 = fpk(Q{}, R{}, Q{});

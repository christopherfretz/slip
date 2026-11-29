namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
template <class... T> auto fb(lib::A i, T... x) { return (i + ... + x); }
lib::A fb1 = fb(lib::A{}, lib::A{}, lib::A{});
template <class... T> auto fr(lib::A i, T... x) { return (x + ... + i); }
lib::A fr1 = fr(lib::A{}, lib::A{}, lib::A{});

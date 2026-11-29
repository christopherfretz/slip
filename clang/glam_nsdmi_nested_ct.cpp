namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
template <class T> struct O { template <class U> struct I { U u{}; bool c = [](auto x) { return x == x; }(u); }; };
O<int>::I<lib::A> oi;

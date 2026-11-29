namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct K { ~K() {} };
K mk();
template <class T> void ut(T) { lib::E a = lib::e1; a = (mk(), lib::e2); lib::A x{}; bool b = (mk(), x) == x; (void)b; }
template void ut<int>(int);

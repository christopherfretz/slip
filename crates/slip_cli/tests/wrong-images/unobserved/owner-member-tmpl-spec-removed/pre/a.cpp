namespace legacy { struct A { template <class T> static int f(T) { return 0; } }; template <> int A::f<int>(int) { return 1; } int m() { return 2; } }
int u() { return legacy::m(); }

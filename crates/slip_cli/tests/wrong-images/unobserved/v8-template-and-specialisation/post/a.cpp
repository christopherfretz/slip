namespace acme { template <class T> int f(T) { return 0; } template <> int f<int>(int) { return 1; } int m() { return 2; } } int u() { return acme::f(1) + acme::f(1.0) + acme::m(); }

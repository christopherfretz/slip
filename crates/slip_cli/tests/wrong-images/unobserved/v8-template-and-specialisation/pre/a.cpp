namespace legacy { template <class T> int f(T) { return 0; } template <> int f<int>(int) { return 1; } int m() { return 2; } } int u() { return legacy::f(1) + legacy::f(1.0) + legacy::m(); }

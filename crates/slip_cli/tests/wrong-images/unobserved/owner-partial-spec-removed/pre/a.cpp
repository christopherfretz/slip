namespace legacy { template <class T> struct T1 { static const int v = 0; }; template <class T> struct T1<T *> { static const int v = 1; }; int m() { return 2; } }
int u() { return legacy::m(); }

#define NAME(x) x
template <class T> int f(T a);
template <class T> int NAME(g)(T) { return 1; }
template <class T> int v = 1;
template <class T> struct C { int d; };

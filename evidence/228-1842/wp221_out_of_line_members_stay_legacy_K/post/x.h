namespace acme {
template <class T> struct R { static int h; static int get(); };
template <class T> int R<T>::h = 1;
template <class T> int R<T>::get() { return h; }
template int R<int>::h;
template int R<int>::get();
template <> int R<char>::h = 2;
struct S { static int x; int f(); };
int S::x = 3;
inline int S::f() { return x; }
} namespace legacy { struct K { int v; }; } namespace acme {
}

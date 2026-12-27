int n = 0; int step(int k) { n = k; return k; }
template <class T> struct St { static int v; };
template <class T> int St<T>::v = step(sizeof(T) == 1 ? 7 : 50);
template <class T> struct K { K(int); int a[sizeof(St<T>::v)]; static int touchme() { return St<T>::v; } enum { E = sizeof(decltype((St<T>::v))) }; int b[1 + 0 * __builtin_constant_p(St<T>::v)]; };
namespace acme { void touch(const K<int> &); }
namespace NS { struct Q { }; template <class T, class = decltype(touch(T{}))> int probe(int) { return 1; } template <class T> int probe(...) { return 0; } }
int r = NS::probe<NS::Q>(0);
int c1 = St<char>::v; 
int s = sizeof(K<int>);
int main() { return n; }

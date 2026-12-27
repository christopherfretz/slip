int f();
namespace {
template <class T> struct X { static int m; };
template <class T> int X<T>::m = f();
}
int u() { return X<int>::m; }

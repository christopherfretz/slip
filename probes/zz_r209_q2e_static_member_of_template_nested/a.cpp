namespace acme { int x() { return 0; } }
namespace legacy { namespace d { template <class T> struct B { static int s; }; } template <class T> int d::B<T>::s = 1; }
int u() { return legacy::d::B<int>::s; }

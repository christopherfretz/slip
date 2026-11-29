namespace acme { int x() { return 0; } }
namespace acme { namespace d { template <class T> struct B { static int s; }; } template <class T> int d::B<T>::s = 1; }
int u() { return acme::d::B<int>::s; }

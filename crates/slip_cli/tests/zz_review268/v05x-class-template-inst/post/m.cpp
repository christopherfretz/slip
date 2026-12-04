namespace acme __attribute__((visibility("hidden"))) { template <class T> struct C { virtual ~C() {} T v(); }; }
namespace acme { template <class T> T C<T>::v() { return T(); } template struct C<int>; }

namespace legacy __attribute__((visibility("hidden"))) { template <class T> struct C { virtual ~C() {} T v(); }; }
namespace legacy { template <class T> T C<T>::v() { return T(); } template struct C<int>; }

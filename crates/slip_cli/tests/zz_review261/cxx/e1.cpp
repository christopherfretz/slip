namespace n { template<class T> struct X { void f(); }; }
namespace n __attribute__((visibility("hidden"))) { template<> struct X<int> { void f(); }; }
void n::X<int>::f() {}
namespace m __attribute__((visibility("hidden"))) { template<class T> struct Y { void f(); }; }
namespace m { template<> struct Y<int> { void f(); }; }
void m::Y<int>::f() {}
namespace q { template<class T> void g(T) {} }
namespace q __attribute__((visibility("hidden"))) { template<> void g<int>(int) {} }

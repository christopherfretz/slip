namespace legacy { template <class T> constexpr int look(T t); }
namespace acme { extern "C" constexpr int hv(int); }
namespace legacy { extern "C" constexpr int hv(int a) { return a; } }
namespace legacy { template <class T> constexpr int look(T t) { return acme::hv(t); } }
int a[legacy::look(3)];
int main() { return sizeof(a) / sizeof(int); }

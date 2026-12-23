namespace legacy { template <class T> constexpr int look(T t); }
namespace legacy { extern "C" constexpr int hv(int); }
namespace legacy { extern "C" constexpr int hv(int a) { return a; } }
namespace legacy { template <class T> constexpr int look(T t) { return legacy::hv(t); } }
int a[legacy::look(3)];
int main() { return sizeof(a) / sizeof(int); }

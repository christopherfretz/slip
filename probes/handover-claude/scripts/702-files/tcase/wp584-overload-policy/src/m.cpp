#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
namespace legacy { struct A { int x; }; }
namespace legacy { template <class T> int h(T) { return 50; } }
namespace legacy { int h(A) { return 7; } }
template <class T> int c(T a) { return h(a); }
int main() { return c(legacy::A{1}); }

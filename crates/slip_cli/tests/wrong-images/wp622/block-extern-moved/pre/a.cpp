namespace legacy { extern "C" int w(int a) { return a; } inline bool same(int (*f)(int)) { return f == &w; } }
namespace legacy { extern "C" int m() { int w(int); return legacy::same(&w) ? 1 : 2; } }
int main() { return legacy::m(); }

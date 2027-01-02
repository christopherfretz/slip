extern "C" int printf(const char *, ...);
namespace legacy { inline int k(int) { return 5; } }
int g();
int main() { printf("%d %d\n", legacy::k(1), g()); }

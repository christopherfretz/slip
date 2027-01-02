extern "C" int printf(const char *, ...);
namespace legacy { inline int k() { return 5; } inline int v = 1; }
int g();
int main() { printf("%d %d\n", legacy::k() + legacy::v, g()); }

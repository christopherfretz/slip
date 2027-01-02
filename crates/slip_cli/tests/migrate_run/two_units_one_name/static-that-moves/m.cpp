extern "C" int printf(const char *, ...);
namespace legacy { static int k() { return 5; } static int v = 1; }
int g();
int main() { printf("%d %d\n", legacy::k() + legacy::v, g()); }

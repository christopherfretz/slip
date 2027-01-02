extern "C" int printf(const char *, ...);
namespace legacy { int k = 5; }
int g();
int main() { printf("%d %d\n", legacy::k, g()); }

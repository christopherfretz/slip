extern "C" int printf(const char *, ...);
namespace legacy { enum { a0 = 1, kMax = 5 }; }
int g();
int main() { printf("%d %d\n", legacy::kMax + legacy::a0 * 10, g()); }

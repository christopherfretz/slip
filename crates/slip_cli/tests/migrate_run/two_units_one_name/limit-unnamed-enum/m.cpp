extern "C" int printf(const char *, ...);
namespace legacy { enum { kMax = 5 }; }
int g();
int main() { printf("%d %d\n", int(legacy::kMax), g()); }

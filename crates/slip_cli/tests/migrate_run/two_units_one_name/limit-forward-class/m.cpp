extern "C" int printf(const char *, ...);
namespace legacy { struct Opaque; }
int g();
int main() { legacy::Opaque *p = nullptr; printf("%d %d\n", p ? 0 : 5, g()); }

namespace legacy { extern "C" { inline int cf(int) { return 0; } } }
int cf(long) { return 2; }
namespace acme { int g() { return ::legacy::cf(1); } }   // E1: rooted qualifier of the kept view
int main() { return acme::g(); }

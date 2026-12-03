namespace legacy { namespace det { inline int f(long) { return 2; } } using namespace det; }
namespace acme { inline int f(int) { return 1; } inline int g() { return f(1) * 10 + legacy::det::f(1L); } }
int main() { return acme::g(); }

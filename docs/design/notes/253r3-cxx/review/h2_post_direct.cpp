namespace legacy { namespace det { inline int f(long) { return 2; } } }
namespace acme {
inline int f(int) { return 1; }
inline int g() { using namespace ::legacy::det; return legacy::det::f(1L); }
}
int main() { return acme::g(); }

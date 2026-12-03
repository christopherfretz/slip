namespace legacy { namespace det { inline int f(long) { return 2; } } }
namespace acme {
inline int f(int) { return 1; }
namespace q { using namespace ::legacy::det; inline int g() { return legacy::det::f(1L); } }
}
int main() { return acme::q::g(); }

namespace legacy { namespace det { inline int f(long) { return 2; } } }
namespace legacy {
inline int f(int) { return 1; }
inline int g() { using namespace ::legacy::det; return f(1L); }
}
int main() { return legacy::g(); }

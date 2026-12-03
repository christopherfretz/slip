namespace legacy { namespace det { inline int f(long) { return 2; } } }   // dependency: stays
namespace legacy {                                                         // owned: moves
inline int f(int) { return 1; }
namespace q { using namespace ::legacy::det; inline int g() { return f(1L); } }
}
int main() { return legacy::q::g(); }

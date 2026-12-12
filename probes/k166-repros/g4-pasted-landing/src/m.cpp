namespace legacy {
namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } }
#define GET(N) X86::get_##N()
inline int m() { return GET(A); }
inline int s() { return GET(B); }
}
int main() { return legacy::m() + legacy::s() - 3; }

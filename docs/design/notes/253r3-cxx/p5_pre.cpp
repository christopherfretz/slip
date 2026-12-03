// a block-scope declaration in a moving function of a staying function.
namespace legacy { inline int f() { return 1; } }                       // stays
namespace legacy { inline int g() { int f(); return f(); } }            // moves
int main() { return legacy::g(); }

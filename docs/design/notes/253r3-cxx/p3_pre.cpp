// a friend redeclaration in a moving class of a staying function; a global f of the same name.
inline int f() { return 9; }
namespace legacy { inline int f() { return 1; } }                                  // stays
namespace legacy { struct C { friend int f(); }; inline int g() { return f(); } } // moves
int main() { return legacy::g(); }

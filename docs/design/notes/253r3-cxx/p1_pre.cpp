// h6: a file-scope definition is the found declaration of later names. f moves.
namespace legacy { int f(); }
int legacy::f() { return 1; }
int u() { return legacy::f(); }
namespace legacy { inline int g() { return f(); } }
int main() { return u() + legacy::g(); }

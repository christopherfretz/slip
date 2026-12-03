int ev = 9;
namespace legacy { extern int ev; }
int legacy::ev = 1;
namespace legacy { inline int g() { extern int ev; return ev; } }
namespace acme { inline int h() { return legacy::ev; } }
int main() { return legacy::g() * 10 + acme::h(); }

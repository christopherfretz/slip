int ev = 9;
namespace legacy { extern int ev; }
int legacy::ev = 1;
namespace legacy { inline int g() { extern int ev; return ev; } }
namespace legacy { inline int h() { return ev; } }
int main() { return legacy::g() * 10 + legacy::h(); }

int h() { return 3; }
int l() { int h(); struct L { friend int h(); }; return h(); }
namespace legacy { int g() { return 0; } }
int main() { return l(); }

namespace legacy { struct B { int m() { return 4; } }; }
template <class T> struct O {
struct L : legacy::B {};
static int g() { L l; return l.legacy::B::m(); }
};
int main() { return O<int>::g(); }

namespace acme {
int m1() { return 0; }
} namespace legacy { extern "C" {
int cs1() { return 9; }
int cs2(int v = 2) { return v; }
} } namespace acme {
int m2() { return 3; }
}
int main() { return acme::m1() + legacy::cs1() + legacy::cs2() + acme::m2(); }

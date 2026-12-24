namespace acme {
int m1() { return 0; }
} namespace legacy { extern "C" {
int cs1() { return 1; }
int cs2(int v = 10) { return v; }
} } namespace acme {
int m2() { return 3; }
}
int main() { return acme::m1() + legacy::cs1() + legacy::cs2() + acme::m2(); }

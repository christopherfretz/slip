namespace legacy {
int m1() { return 0; }
extern "C" {
int cs1() { return 1; }
int cs2(int v = 2) { return v; }
}
int m2() { return 3; }
}
int main() { return legacy::m1() + legacy::cs1() + legacy::cs2() + legacy::m2(); }

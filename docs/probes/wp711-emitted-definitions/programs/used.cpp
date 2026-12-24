template <class T> struct Reg { __attribute__((used)) static int r() { return 50; } __attribute__((used, section("zork"))) static inline int v = 1; };
#ifdef INST
int z = sizeof(Reg<int>);
#endif
int main() { return 0; }

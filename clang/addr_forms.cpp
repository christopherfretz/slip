namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct M { lib::E me; lib::A ma; static lib::A sa; };
lib::A M::sa{};
void fz() { lib::E e = lib::e1; auto p = &e; auto pm = &M::me; auto pa = &M::ma; auto ps = &M::sa; (void)p; (void)pm; (void)pa; (void)ps; }

namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }
struct C { operator int() const { return 1; } operator lib::E() const { return lib::e1; } };
struct P { int x; };
struct C2 { operator int() const { return 1; } };
union U { P p; int i; };
struct WithU { union { P q; int j; }; };
void fa() { int i = 0; C c; lib::E e = lib::e1; lib::E& re = e; i = c; i = e; e = lib::e2; re = lib::e2; e = c; U u{}; u.p = P{}; u = U{}; WithU w{}; w.q = P{}; P p1{}, p2{}; p1 = p2; P& rp = p1; rp = p2; int a[2] = {}; a[e] = 1; e[a] = 2; C2 c2; i += c2; i = c2; }

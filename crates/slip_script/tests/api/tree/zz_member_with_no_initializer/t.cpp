struct M { M(); };
struct B { B(); };
struct S { int k; M m; };
struct D : B { int d; };
S a{};
S b = {1};
S f() { return S{}; }
D g() { return {}; }

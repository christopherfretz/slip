int g(int);
struct S { explicit(sizeof(int) == 4) S(int) { g(1); } };

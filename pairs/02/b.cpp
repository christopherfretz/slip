int g(int);
struct S { explicit(sizeof(int) == 8) S(int) { g(1); } };

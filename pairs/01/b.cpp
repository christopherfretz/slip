int g(int);
struct S { explicit(sizeof(char) == 1) S(int) { g(1); } };

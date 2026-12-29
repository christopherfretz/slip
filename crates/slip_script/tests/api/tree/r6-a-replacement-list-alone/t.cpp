#define DECLARATION int one = 1;
#define STATEMENT return a;
#define BASE public B
#define INIT m(3)
#define ATTRIBUTE nodiscard
struct B { int m; B() : INIT {} };
struct D : BASE {};
DECLARATION
[[ATTRIBUTE]] int f(int a) { STATEMENT }

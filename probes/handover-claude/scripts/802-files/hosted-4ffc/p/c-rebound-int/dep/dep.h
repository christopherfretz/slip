namespace legacy {
struct Base { int m() { return 1; } };
using AL = Base;
struct OB { int m() { return 2; } };
struct Rd { using AL = OB; };
}

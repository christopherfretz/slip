int g(int);
struct S { int m; S() try : m(1) { g(1); } catch (...) {} };

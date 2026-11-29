int g(int);
struct S { int m; S() try : m(2) { g(1); } catch (...) {} };

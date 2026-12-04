namespace acme __attribute__((visibility("hidden"))) { struct S { virtual ~S(); int m(); }; S::~S() {} int S::m() { return 1; } }

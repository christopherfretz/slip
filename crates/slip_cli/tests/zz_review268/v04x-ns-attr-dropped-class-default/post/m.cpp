namespace acme { struct __attribute__((visibility("default"))) S { virtual ~S(); int m(); }; S::~S() {} int S::m() { return 1; } }

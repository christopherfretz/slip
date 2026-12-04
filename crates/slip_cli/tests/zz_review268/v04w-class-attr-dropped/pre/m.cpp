namespace legacy __attribute__((visibility("hidden"))) { struct __attribute__((visibility("default"))) S { virtual ~S(); int m(); }; S::~S() {} int S::m() { return 1; } }

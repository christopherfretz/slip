namespace acme { struct S { virtual ~S(); int m(); }; }
namespace acme __attribute__((visibility("hidden"))) { S::~S() {} int S::m() { return 1; } }

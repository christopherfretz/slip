namespace legacy __attribute__((visibility("hidden"))) { struct S { virtual ~S(); int m(); }; }
namespace legacy { S::~S() {} int S::m() { return 1; } }

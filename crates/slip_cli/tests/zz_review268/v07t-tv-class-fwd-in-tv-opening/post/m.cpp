namespace acme { struct S; }
namespace acme __attribute__((type_visibility("default"))) { struct S { virtual ~S(); }; S::~S() {} }

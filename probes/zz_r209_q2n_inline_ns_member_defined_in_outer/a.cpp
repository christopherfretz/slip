namespace acme { int x() { return 0; } }
namespace legacy { inline namespace v1 { int g(); } int v1::g() { return 1; } }

namespace legacy { static_assert(sizeof(int) >= 2); struct S { int s; }; }
namespace legacy { static_assert(sizeof(int) >= 2); }
namespace legacy { constexpr int k() { return 1; } }
int main() { return legacy::k(); }

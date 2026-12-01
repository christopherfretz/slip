namespace ext { enum E { a }; }
namespace legacy { constexpr int operator+(ext::E, long) { return 7; }
  namespace in { struct Z {}; constexpr int operator+(Z, int) { return 0; } constexpr int u() { return ext::a + 1; } } struct K { int v; }; }
int main() { return (legacy::in::u() == 1 ? 0 : 1) + legacy::K{}.v; }

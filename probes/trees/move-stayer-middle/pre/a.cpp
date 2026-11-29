namespace legacy {
  constexpr int a() { return 1; }
  constexpr int s() { return 2; }
  constexpr int b() { return 3; }
}
static_assert(legacy::a() == 1);
static_assert(legacy::s() == 2);
static_assert(legacy::b() == 3);

namespace acme {
  constexpr int a() { return 1; }
  } namespace legacy {
  constexpr int s() { return 2; }
  } namespace acme {
  constexpr int b() { return 3; }
}
static_assert(acme::a() == 1);
static_assert(legacy::s() == 2);
static_assert(acme::b() == 3);

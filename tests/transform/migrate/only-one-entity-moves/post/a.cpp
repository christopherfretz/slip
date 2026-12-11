namespace acme {
} namespace legacy { constexpr int a() { return 1; } } namespace acme {
constexpr int g() { return ::legacy::a() + 1; }
} namespace legacy { constexpr int b() { return ::acme::g() + 1; } } namespace acme {
}
static_assert(legacy::a() == 1);
static_assert(acme::g() == 2);
static_assert(legacy::b() == 3);
int main() { return 0; }

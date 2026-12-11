namespace legacy {
constexpr int a() { return 1; }
constexpr int g() { return a() + 1; }
constexpr int b() { return g() + 1; }
}
static_assert(legacy::a() == 1);
static_assert(legacy::g() == 2);
static_assert(legacy::b() == 3);
int main() { return 0; }

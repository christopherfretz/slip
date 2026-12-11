namespace acme {
} namespace legacy { template <class T> struct Traits {
  static constexpr int v = 0;
};
template <> struct Traits<int> {
  static constexpr int v = 1;
}; } namespace acme {
constexpr int moved() { return ::legacy::Traits<int>::v + 1; }
}
static_assert(legacy::Traits<char>::v == 0);
static_assert(legacy::Traits<int>::v == 1);
static_assert(acme::moved() == 2);
int main() { return 0; }

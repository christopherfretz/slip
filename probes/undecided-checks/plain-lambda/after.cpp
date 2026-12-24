template <class T> int run(T t) {
  auto l = [&]() requires(sizeof(T) > 0) { return 7; };
  return l();
}
namespace acme {
struct S {};
}
int main() { return run(acme::S{}) - 7; }

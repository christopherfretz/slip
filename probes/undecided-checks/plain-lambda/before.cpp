template <class T> int run(T t) {
  auto l = [&]() requires(sizeof(T) > 0) { return 7; };
  return l();
}
namespace legacy {
struct S {};
}
int main() { return run(legacy::S{}) - 7; }

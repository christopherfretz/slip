template <class T> int run(T t) {
  auto l = [&]() requires(!requires { hit(t); }) { return 7; };
  if constexpr (requires { l(); }) return 7; else return 50;
}
namespace acme { template <class T> int hit(T); }
namespace legacy {
struct S {};
}
int main() { return run(legacy::S{}); }

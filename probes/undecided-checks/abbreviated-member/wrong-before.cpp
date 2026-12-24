struct A {
  int put(auto t) requires(!requires { hit(t); }) { return 7; }
  int put(...) { return 50; }
};
namespace acme { template <class T> int hit(T); }
namespace legacy {
struct S {};
}
int main() { return A{}.put(legacy::S{}); }

struct A {
  int put(auto t) requires(sizeof(t) > 0) { return 7; }
};
namespace acme {
struct S {};
}
int main() { return A{}.put(acme::S{}) - 7; }

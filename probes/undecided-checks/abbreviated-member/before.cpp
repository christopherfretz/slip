struct A {
  int put(auto t) requires(sizeof(t) > 0) { return 7; }
};
namespace legacy {
struct S {};
}
int main() { return A{}.put(legacy::S{}) - 7; }

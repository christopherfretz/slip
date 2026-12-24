template <class E> struct tup { tup(E) requires(sizeof(E) > 0) {} };
namespace legacy {
struct S {};
}
tup t{legacy::S{}};
int main() { return 0; }

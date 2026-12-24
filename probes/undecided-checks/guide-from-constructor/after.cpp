template <class E> struct tup { tup(E) requires(sizeof(E) > 0) {} };
namespace acme {
struct S {};
}
tup t{acme::S{}};
int main() { return 0; }


namespace n {
struct S {};
void only_adl(S) {}
void both_fn(S) {}
}
using n::both_fn;
void f(n::S s) {
    only_adl(s);
    both_fn(s);
}

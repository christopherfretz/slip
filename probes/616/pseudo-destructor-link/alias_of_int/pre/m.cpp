// The owned function `f` moves from `legacy` to `acme`. The call in `h` finds the overloads by its argument.
namespace acme {
struct E {};
template <class T> char f(const T&, ...);
}
namespace legacy {
int f(const acme::E&, int);
}
template <class T> struct Q0T { using t = acme::E; };
template <class T> using Q0 = typename Q0T<T>::t;
template <class T> int h(T x) {
    auto l = [](auto* p) {
        using I = int;
        p->I::~I();
    };
    l(&x);
    return sizeof(f(Q0<T>{}, 0)) == 1 ? 7 : 50;
}
int main() { return h(1); }

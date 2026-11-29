int global_var = 1;
void global_fn() {}

namespace ns {
struct C {
    int m;
    void mf();
    static int sm;
    struct Nested {};
};
void C::mf() {}
int C::sm = 0;

template <class T> struct Tpl {};
template <> struct Tpl<int> {};
template <class T> struct Tpl<T*> {};

extern "C" void c_fn();
extern "C" {
void c_fn2();
int c_var = 1;
}
}


namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
#define DARG_EQ(T) (T{} == T{})
template <class T>
bool fn_darg(T a, bool b = (T{} == T{}), bool m = DARG_EQ(T)) {
    return b && m;
}
template <class T>
struct Box {
    bool mem_darg(T a, bool b = (T{} == T{}), bool m = DARG_EQ(T)) const {
        return b && m;
    }
};
bool r1 = fn_darg(lib::A{});
bool r2 = Box<lib::A>{}.mem_darg(lib::A{});

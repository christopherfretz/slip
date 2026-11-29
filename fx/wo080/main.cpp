
namespace lib {
struct A { int v; };
constexpr bool operator==(A, A) { return true; }
}
#define REQ_EQ(T) (T{} == T{})
template <class T>
concept HasEqDirect = requires(T a, T b) { a == b; };
template <class T>
concept HasEqMacro = requires(T a) { REQ_EQ(T); };

template <class T>
    requires (T{} == T{})
int req_direct(T) { return 1; }

template <class T>
    requires REQ_EQ(T)
int req_macro(T) { return 2; }

static_assert(HasEqDirect<lib::A>);
static_assert(HasEqMacro<lib::A>);
int r1 = req_direct(lib::A{});
int r2 = req_macro(lib::A{});


namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
enum E { e1 = 1 };
}
#define VT_EQ(T) (T{} == T{})
template <class T> bool vt_direct = (T{} == T{});
template <class T> bool vt_macro = VT_EQ(T);
template <class T> struct Box {
    static inline bool sdm_direct = (T{} == T{});
    static inline bool sdm_macro = VT_EQ(T);
};
bool b1 = vt_direct<lib::A>;
bool b2 = vt_direct<lib::E>;
bool b3 = vt_macro<lib::A>;
bool b4 = vt_macro<lib::E>;
bool b5 = Box<lib::A>::sdm_direct;
bool b6 = Box<lib::A>::sdm_macro;

template <class U> constexpr int fsp(U u) { return 0; }
namespace legacy {
template <class U> constexpr int fsp(U u) { return u.p; }
template <class T> struct FS { friend constexpr int fsp<>(FS); private: int p = 10; };
struct Other {};
}

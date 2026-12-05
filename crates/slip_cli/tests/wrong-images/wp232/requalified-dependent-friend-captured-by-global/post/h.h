template <class U> constexpr int fsp(U u) { return 0; }
namespace acme {
template <class U> constexpr int fsp(U u) { return u.p; }
}
namespace legacy {
template <class T> struct FS { friend constexpr int fsp<>(FS); private: int p = 10; };
}
namespace acme {
struct Other {};
}

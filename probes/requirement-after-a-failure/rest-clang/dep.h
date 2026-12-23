struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
namespace acme { int hit(const K<int> &); }
template <class T, class U> concept Is = true;
template <class T> concept C = requires (T t) { { T::nope } -> Is<decltype(hit(t))>; };

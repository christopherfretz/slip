
namespace outer {
struct S {};
inline namespace inl1 {
    inline namespace inl2 {}
}
}
outer::S s_v;

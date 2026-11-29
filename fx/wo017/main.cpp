
namespace base_ns {
struct GrandBase {};
struct Base : GrandBase {};
}
namespace outer_ns {
struct Outer {
    struct Inner : base_ns::Base {};
};
}
outer_ns::Outer::Inner v;

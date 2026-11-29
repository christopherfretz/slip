
namespace outer_ns {
struct Outer {
    enum Unscoped { u1 = 1 };
    enum class Scoped { s1 = 1 };
};
}
outer_ns::Outer::Unscoped ue_v;
outer_ns::Outer::Scoped se_v;

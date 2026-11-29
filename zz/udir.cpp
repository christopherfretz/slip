namespace other { struct P { int v; }; }
namespace legacy {
namespace ops { bool operator==(other::P, other::P) { return true; } }
using namespace ops;
struct Box {
    int x;
    bool operator==(const Box&) const { return true; }
    bool inl(other::P a, other::P b) const { return a == b; }
    bool ool(other::P a, other::P b) const;
    struct Nested { bool n(other::P a, other::P b) const { return a == b; } };
    bool lam(other::P a, other::P b) const { return [&] { return a == b; }(); }
    template <class T> bool tm(T a, T b) const { return a == b; }
};
bool Box::ool(other::P a, other::P b) const { return a == b; }
bool use = Box{}.tm(other::P{}, other::P{});
}


namespace other {
struct P { int v; };
}
namespace legacy {
namespace ops {
bool operator==(other::P a, other::P b) { return a.v == b.v; }
}
using namespace ops;
struct Box {
    int x;
    bool operator==(const Box& o) const { return x == o.x; }
    bool same(other::P a, other::P b) const {
        return a == b;
    }
};
}

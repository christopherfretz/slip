#include "shapes/describe.h"

namespace legacy::describe {

std::size_t width_of(Descriptor<^^legacy::Point> column) { return column.size; }
std::size_t width_of(Descriptor<^^legacy::Color> column) { return column.size + 1; }
std::size_t width_of(const Descriptor<^^legacy::Range<int>> &column) { return column.size + 2; }

std::size_t Schema::row_size() const { return width_of(point) + width_of(color); }

namespace {
constexpr std::array<std::size_t, 3> kMembers = {
    member_count<^^Point>,
    member_count<^^Shape>,
    member_count<^^legacy::Range<int>>,
};
static_assert(member_count<^^legacy::Shape> == 3);
static_assert(Descriptor<^^Color>::is_enum && !Descriptor<^^Point>::is_enum);
}  // namespace

}  // namespace legacy::describe

namespace legacy {

std::size_t stored_bytes(const Shape &shape) {
    return shape.name.size() + describe::packed_size<^^Point>(shape.outline.size()) +
           describe::Descriptor<^^legacy::ShapeId>::size + describe::Schema{}.row_size() +
           describe::width_of(describe::Descriptor<^^Range<int>>{});
}

std::string schema() {
    std::string out;
    const describe::ShapeColumn column{{}, 8};
    out += std::to_string(column.end());
    out += '/';
    out += std::to_string(describe::Span<>{2}.bytes());
    out += ' ';
    out += describe::name_of(describe::Descriptor<^^legacy::Point>{});
    out += ':';
    out += std::to_string(describe::kMembers[0]);
    out += ' ';
    out += describe::name_of(describe::Descriptor<^^legacy::Color>{});
    out += ' ';
    out += describe::Descriptor<^^Shape>::name;
    out += ':';
    out += std::to_string(describe::kMembers[1]);
    out += ' ';
    out += describe::Descriptor<^^legacy::ShapeId>::name;
    return out;
}

}  // namespace legacy

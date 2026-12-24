#pragma once

#include <array>
#include <cstddef>
#include <meta>
#include <string_view>

#include "shapes/types.h"

namespace legacy::describe {

// What is known at compile time about one reflected type.
template <std::meta::info Type>
struct Descriptor {
    static constexpr std::size_t size = std::meta::size_of(Type);
    static constexpr std::string_view name = std::meta::identifier_of(Type);
    static constexpr bool is_enum = std::meta::is_enum_type(Type);
};

template <std::meta::info Type>
inline constexpr std::size_t member_count =
    std::meta::nonstatic_data_members_of(Type, std::meta::access_context::unchecked()).size();

template <std::meta::info Type>
constexpr std::size_t packed_size(std::size_t count) {
    return Descriptor<Type>::size * count;
}

// Column types: the reflected type is part of each signature.
struct Schema {
    Descriptor<^^legacy::Point> point;
    Descriptor<^^legacy::Color> color;

    std::size_t row_size() const;
};

// A column is what it describes, plus a position.
struct ShapeColumn : Descriptor<^^legacy::Shape> {
    using base = Descriptor<^^legacy::Shape>;
    std::size_t position = 0;
    std::size_t end() const { return position + base::size; }
};

// Without an argument, the span of a shape.
template <std::meta::info Type = ^^legacy::Shape>
struct Span {
    std::size_t count = 1;
    std::size_t bytes() const { return packed_size<Type>(count); }
};

std::size_t width_of(Descriptor<^^legacy::Point> column);
std::size_t width_of(Descriptor<^^legacy::Color> column);
std::size_t width_of(const Descriptor<^^legacy::Range<int>> &column);

template <std::meta::info Type>
std::string_view name_of(Descriptor<Type>) {
    return Descriptor<Type>::name;
}

}  // namespace legacy::describe

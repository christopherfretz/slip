#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace legacy {

struct Point {
    std::int32_t x = 0;
    std::int32_t y = 0;

    friend bool operator==(const Point &, const Point &) = default;
};

enum class Color : std::uint8_t { Red, Green, Blue };

struct Shape {
    std::string name;
    Color color = Color::Red;
    std::vector<Point> outline;
};

using ShapeId = std::uint32_t;

template <class T>
struct Range {
    T first{};
    T last{};
    bool contains(const T &v) const { return !(v < first) && !(last < v); }
};

std::int64_t doubled_area(const Shape &shape);
std::optional<Point> centre(const Shape &shape);
const char *to_string(Color color);

// Answers from the reflection side (describe.cpp).
std::size_t stored_bytes(const Shape &shape);
std::string schema();

}  // namespace legacy

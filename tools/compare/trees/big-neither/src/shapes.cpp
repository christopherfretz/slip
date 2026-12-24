#include "shapes/types.h"

#include <numeric>

namespace legacy {

std::int64_t doubled_area(const Shape &shape) {
    std::int64_t sum = 0;
    const auto &p = shape.outline;
    for (std::size_t i = 0; i < p.size(); ++i) {
        const Point &a = p[i];
        const Point &b = p[(i + 1) % p.size()];
        sum += std::int64_t{a.x} * b.y - std::int64_t{b.x} * a.y;
    }
    return sum < 0 ? -sum : sum;
}

std::optional<Point> centre(const Shape &shape) {
    if (shape.outline.empty()) return std::nullopt;
    Point sum = std::accumulate(shape.outline.begin(), shape.outline.end(), Point{},
                                [](Point a, const Point &b) { return Point{a.x + b.x, a.y + b.y}; });
    const auto n = static_cast<std::int32_t>(shape.outline.size());
    return Point{sum.x / n, sum.y / n};
}

const char *to_string(Color color) {
    switch (color) {
        case Color::Red: return "red";
        case Color::Green: return "green";
        case Color::Blue: return "blue";
    }
    return "?";
}

}  // namespace legacy

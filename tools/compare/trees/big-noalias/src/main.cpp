#include <iostream>

#include "app/model.h"
#include "cfg/config.h"
#include "net/message.h"
#include "shapes/types.h"


namespace legacy::log {
std::string joined_labels();
}

static int shapes() {
    legacy::Shape square{"square", legacy::Color::Green, {{0, 0}, {4, 0}, {4, 4}, {0, 4}}};
    legacy::ShapeId id = 7;
    const auto middle = legacy::centre(square);
    const legacy::Range<int> range{0, 4};
    std::cout << id << ' ' << square.name << ' ' << legacy::to_string(square.color) << ' '
              << legacy::doubled_area(square) << ' ' << middle->x << ',' << middle->y << ' '
              << range.contains(middle->x) << ' ' << legacy::stored_bytes(square) << ' '
              << legacy::schema() << '\n';
    return middle == legacy::Point{2, 2} ? 0 : 1;
}

static void model() {
    using namespace legacy;
    Header h;
    h.length = 40;
    h.level = Level::Error;
    Tail t{.checksum = 9};
    std::cout << level_name(h.level) << ' ' << level_name(static_cast<Level>(5)) << ' '
              << layout_of_header() << wire_size(h, t) << ' ' << log::joined_labels() << '\n';
}

static void messages() {
    legacy::net::Session s("peer");
    const int a = s.accept(legacy::net::Login{"ada", 2});
    const int b = s.accept(legacy::net::Envelope<legacy::net::Logout>{{1}, 5});
    std::cout << a << ' ' << b << ' ' << s.trace() << '\n';
}

int main() {
    const int status = shapes();
    model();
    messages();
    const legacy::Settings s{{"a", 4, {}}, {"bc", -3, {}}};
    std::cout << legacy::checksum(s) << ' ' << legacy::footprint() << '\n';
    return status;
}

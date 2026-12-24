#include "app/model.h"

#include <array>

namespace legacy {
namespace {

consteval std::size_t field_count(std::meta::info record) {
    return std::meta::nonstatic_data_members_of(record, std::meta::access_context::unchecked()).size();
}

struct Field {
    const char *name;
    std::size_t offset;
    std::size_t size;
};

template <std::meta::info Record>
consteval auto fields() {
    std::array<Field, field_count(Record)> out{};
    std::size_t i = 0;
    for (std::meta::info m : std::meta::nonstatic_data_members_of(Record, std::meta::access_context::unchecked()))
        out[i++] = Field{std::define_static_string(std::meta::identifier_of(m)),
                         static_cast<std::size_t>(std::meta::offset_of(m).bytes), std::meta::size_of(m)};
    return out;
}

template <std::meta::info Record>
constexpr auto table = fields<Record>();

template <std::meta::info Enum>
consteval std::size_t enumerator_count() {
    return std::meta::enumerators_of(Enum).size();
}

template <typename E, std::meta::info Enum = ^^E>
std::string_view enum_name(E value) {
    static constexpr auto names = [] {
        std::array<std::pair<E, const char *>, enumerator_count<Enum>()> out{};
        std::size_t i = 0;
        for (std::meta::info e : std::meta::enumerators_of(Enum))
            out[i++] = {std::meta::extract<E>(e), std::define_static_string(std::meta::identifier_of(e))};
        return out;
    }();
    for (const auto &[v, name] : names)
        if (v == value) return name;
    return "unknown";
}

static_assert(field_count(^^legacy::Header) == 3);
static_assert(enumerator_count<^^Level>() == 3);
static_assert(std::meta::dealias(^^Tail) == ^^detail::Trailer);

}  // namespace

std::string_view level_name(Level level) { return enum_name(level); }

std::string Codec<^^legacy::Header>::layout() {
    std::string out;
    for (const Field &f : table<^^legacy::Header>) {
        out += f.name;
        out += '@';
        out += std::to_string(f.offset);
        out += '+';
        out += std::to_string(f.size);
        out += ' ';
    }
    return out;
}

std::string layout_of_header() { return Codec<^^Header>::layout(); }

std::size_t encoded(const Codec<^^legacy::Header> &, const Header &value) {
    std::size_t n = value.length;
    for (const Field &f : table<^^Header>) n += f.size;
    return n;
}

std::size_t encoded(const Codec<^^legacy::Tail> &codec, const Tail &value) {
    return codec.bytes + (value.checksum ? table<^^detail::Trailer>.size() : 0);
}

std::size_t wire_size(const Header &header, const Tail &tail) {
    return encoded(Codec<^^Header>{}, header) + encoded(Codec<^^Tail>{}, tail);
}

}  // namespace legacy

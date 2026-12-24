#ifndef APP_MODEL_H
#define APP_MODEL_H
#include <cstdint>
#include <string>
#include <string_view>

#if defined(__cpp_impl_reflection)
#include <meta>
#endif

namespace legacy {

enum class Level { Debug = 1, Info = 2, Error = 8 };

struct Header {
    std::uint16_t version = 3;
    std::uint32_t length = 0;
    Level level = Level::Info;
};

namespace detail {
struct Trailer {
    std::uint64_t checksum = 0;
};
}  // namespace detail

using Tail = detail::Trailer;

std::string_view level_name(Level level);
std::string layout_of_header();
std::size_t wire_size(const Header &header, const Tail &tail);

#if defined(__cpp_impl_reflection)
template <std::meta::info Record>
struct Codec;

template <>
struct Codec<^^legacy::Header> {
    static std::string layout();
};

template <>
struct Codec<^^legacy::Tail> {
    static constexpr std::size_t bytes = std::meta::size_of(^^legacy::Tail);
};

std::size_t encoded(const Codec<^^legacy::Header> &codec, const Header &value);
std::size_t encoded(const Codec<^^legacy::Tail> &codec, const Tail &value);
#endif

}  // namespace legacy
#endif

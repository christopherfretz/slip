#pragma once
#include <meta>
#include <type_traits>
#include <vector>
#include "net/message.h"

namespace legacy::net {

template <auto Type> inline constexpr int message_id = -1;
template <> inline constexpr int message_id<^^legacy::net::Login> = 10;
template <> inline constexpr int message_id<^^legacy::net::Logout> = 11;

template <class T, std::meta::info R = ^^T> struct Slot {
    using type = T;
    static constexpr int id = message_id<R>;
    template <std::meta::info Other> static constexpr bool same = R == Other;
    template <std::meta::info Other> int distance(Slot<typename [:Other:]> = {}) const { return message_id<Other> - id; }
};
template <class T, std::meta::info R> struct Slot<Envelope<T>, R> {
    using type = Envelope<T>;
    static constexpr int id = 100 + message_id<^^T>;
};

template <std::meta::info... Types> struct Registry {
    static constexpr std::size_t count = sizeof...(Types);
    static constexpr int total = (message_id<Types> + ... + 0);
    template <class T> static constexpr bool knows = ((^^T == Types) || ...);
};
using Known = Registry<^^legacy::net::Login, ^^legacy::net::Logout>;

template <class R> struct Router { std::vector<int> seen; template <std::meta::info T> int route() { seen.push_back(message_id<T>); return R::template knows<typename [:T:]> ? seen.back() : 0; } };

}  // namespace legacy::net

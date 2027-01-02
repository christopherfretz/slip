#pragma once
namespace legacy::vend::data {
struct CodecBase { static int kind() { return 1; } };
template <class T> struct Codec;
struct Box { enum Error { none = 0, bad = 1 }; };
}

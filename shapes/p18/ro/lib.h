#pragma once
namespace legacy {                            // read-only code declaring directly into the from-namespace
struct Nano {}; struct Micro {};
template <class A, class B> long conv(long v) { return v / 1000; }
}

#pragma once
#include <cstdint>
namespace legacy { namespace clk {
template <class T> struct Gauge {
    bool on(int k) const { return k > 0; }
    bool armed() const { return true; }
    void note(int, uint64_t) {}
};
template <class T> struct Gate { static Gauge<T>& gauge() { static Gauge<T> g; return g; } };
inline uint64_t now_ns() { return 7; }
} }
#define WRAPPERS(TR, lc, kind, name)                                  \
extern "C"                                                            \
{                                                                     \
    void lc##start_##name##_(uint64_t* t)                             \
    {                                                                 \
        using namespace legacy::clk;                                  \
        if (Gate<TR >::gauge().on(kind) && Gate<TR >::gauge().armed()) \
            *t = now_ns();                                            \
        else                                                          \
            *t = 0;                                                   \
    }                                                                 \
    void lc##stop_##name##_(const uint64_t* t)                        \
    {                                                                 \
        using namespace legacy::clk;                                  \
        if (*t != 0)                                                  \
            Gate<TR >::gauge().note(kind, now_ns() - *t);             \
    }                                                                 \
}                                                                     \
enum semi_##lc##name { semi_v_##lc##name = 0 }

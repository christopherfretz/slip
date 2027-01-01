#pragma once
namespace legacy { namespace clk {
template <class T> struct Gate { static bool on(int k) { return k > 0; } };
} }
#define WRAPPERS(TR, lc, kind, name)                                  \
extern "C"                                                            \
{                                                                     \
    int lc##start_##name##_(int* t)                                   \
    {                                                                 \
        using namespace legacy::clk;                                  \
        *t = Gate<TR >::on(kind) ? 1 : 0;                             \
        return 0;                                                     \
    }                                                                 \
}                                                                     \
enum semi_##lc##name { semi_v_##lc##name = 0 }

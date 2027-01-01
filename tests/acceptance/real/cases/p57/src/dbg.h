#pragma once
namespace legacy { namespace proj { namespace log {
struct Debug {
    static Debug& get() { static Debug d; return d; }
    bool on() const { return true; }
    int stream() const { return 0; }
};
} } }
#define dbg \
if(legacy::proj::log::Debug::get().on()) \
legacy::proj::log::Debug::get().stream()

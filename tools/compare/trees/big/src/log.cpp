#include "app/model.h"

#include <map>

namespace legacy::log {
std::map<Level, std::string> labels() {
    return {{Level::Debug, "debug"}, {Level::Error, std::string(level_name(Level::Error))}};
}
std::string joined_labels() {
    std::string out;
    for (const auto &[level, text] : labels()) out += std::to_string(static_cast<int>(level)) + '=' + text + ';';
    return out;
}
}  // namespace legacy::log

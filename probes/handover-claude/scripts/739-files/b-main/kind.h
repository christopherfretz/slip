#pragma once
namespace legacy {
enum class Kind {
#define HANDLE_VALUE(Name) Name##Val,
#include "table.def"
};
}

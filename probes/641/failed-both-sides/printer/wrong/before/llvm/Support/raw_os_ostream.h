#pragma once
#include "llvm/Support/raw_ostream.h"
namespace llvm { struct raw_os_ostream : raw_ostream { raw_os_ostream(std::ostream &) { } }; }

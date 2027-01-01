// read-only: legacy::proj also has a read-only member, so the name legacy::proj stays after the move
#pragma once
namespace legacy::proj { struct Kept { int v = 0; }; }

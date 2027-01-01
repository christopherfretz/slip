#pragma once
#define SET_OPS() namespace { enum Flag { kA = 1, kB = 2 }; Flag operator|(Flag, Flag) { return kB; } }

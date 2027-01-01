#pragma once
#define SET_TOPIC(NAME) namespace { static const char* topic_slot(int) { return NAME; } enum { TOPIC_SLOT_ = 0 }; }
#define TOPIC() topic_slot(TOPIC_SLOT_)
#define SET_UNIT() namespace { constexpr int operator""_u(unsigned long long v) { return static_cast<int>(v); } }
#define SET_OP(T) namespace { int operator+(T, int v) { return v; } }

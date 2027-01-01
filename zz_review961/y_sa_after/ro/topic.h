#pragma once
#define SET_TOPIC(NAME) namespace { static const char* topic_slot(int) { return NAME; } enum { TOPIC_SLOT_ = 0 }; }
#define TOPIC() topic_slot(TOPIC_SLOT_)
#define DEF_V(N) static int v_slot = N;
#define DEF_REG() static int reg_slot = TOPIC()[0];

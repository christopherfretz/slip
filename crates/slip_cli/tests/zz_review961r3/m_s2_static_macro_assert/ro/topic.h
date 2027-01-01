#pragma once
#define SET_TOPIC(NAME) static const char* topic_slot(int) { return NAME; }
#define TOPIC() topic_slot(0)
#define ID(x) x
#define IN_RX legacy::proj::rx::

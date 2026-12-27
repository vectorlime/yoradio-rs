// The Arduino functions the AAC decoder calls.
#pragma once

#include <algorithm>
#include <cassert>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using std::max;
using std::min;

// `malloc` of ESP-IDF puts large blocks into PSRAM by itself.
inline bool psramFound() { return false; }
inline void* ps_malloc(size_t size) { return malloc(size); }
inline void* ps_calloc(size_t count, size_t size) { return calloc(count, size); }

// Stands in for the `Audio` class of the C++ firmware: only what the AAC decoder uses of it.
#pragma once

#include <memory>

#include "Arduino.h"

class Audio {
  public:
    // Damaged frames are common in streams; the decoder reports them by its return value too.
    template <typename... Args> static void AUDIO_LOG_IMPL(uint8_t, const char*, int, const char*, Args&&...) {}
};

// An owned block of memory for plain structures.
template <typename T> class ps_ptr {
  public:
    bool alloc(const char* = nullptr) { return calloc_array(1); }
    bool alloc(size_t bytes) { return calloc_array((bytes + sizeof(T) - 1) / sizeof(T)); }
    bool alloc_array(size_t count, const char* = nullptr) { return calloc_array(count); }
    bool calloc_array(size_t count, const char* = nullptr) {
        mem.reset(static_cast<T*>(::calloc(count, sizeof(T))));
        return valid();
    }
    void     reset() { mem.reset(); }
    bool     valid() const { return mem != nullptr; }
    T*       get() const { return mem.get(); }
    T*       operator->() const { return mem.get(); }
    T&       operator*() const { return *mem; }
    T&       operator[](size_t index) const { return mem.get()[index]; }
    explicit operator bool() const { return valid(); }

  private:
    struct Free { void operator()(T* block) const { ::free(block); } };
    std::unique_ptr<T, Free> mem;
};

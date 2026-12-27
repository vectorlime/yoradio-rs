The AAC decoder (FAAD2) of the C++ firmware, copied from `src/audioI2S/aac_decoder/libfaad` of
`yoRadio-S31-5inch-main`. Code from FAAD2 is copyright (c) Nero AG, www.nero.com; its license is the
GPL, version 2 or later. Changed only where a compiler for computers rejects the code or warns, where
decoders shared a variable, and:

- `faad_mdct_end` frees the tables of the FFT; `NeAACDecInit` refuses a profile before it
  allocates anything; `allocate_channel_pair` gives both channels the same size; `decode_sce_lfe`
  has room for the second channel of Parametric Stereo; `sbr_grid` and `envelope_time_border_vector`
  refuse impossible borders, and `sbr_channel_pair_element` restores all of them.
- the work buffers of the FFT have the size it needs; they were eight times as large.

After changes run damaged data through the decoder under AddressSanitizer.

Our own files are `Audio.h`, `Arduino.h` and `stdint-gcc.h`, which stand in for the parts of the
Arduino firmware the decoder includes, and `decoders.cpp` with the C interface for Rust.

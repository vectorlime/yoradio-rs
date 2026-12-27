The MP3 decoder minimp3, unchanged, and decoders of Xiph.Org, only the files a decoder needs. Changed because of warnings: in Tremor a
second `const` in the lookup tables, `labs` and the type of `point` in `sharedbook.c`; in libopus the
start value of `cos_LSF_QA` in `NLSF2A.c`. Tremor also got these changes, because a header of a few
bytes could ask for any amount of memory:

- The result of every allocation is checked. `ogg/os_types.h` sends the allocations through
  `vorbis.c`, which remembers a failure, because the errors of Tremor do not tell it from bad data.
- A codebook has at most 65536 entries, and one with values has dimensions (`codebook.c`).
- `vorbis_book_init_decode` and `vorbis_book_decodevs_add` need no `alloca` for data whose size the
  stream chooses.

The versions:

- `minimp3`: commit 43ca0d8b, https://github.com/lieff/minimp3, public domain (CC0)
- `opus`: libopus 1.6.1 (commit 22244de5), https://gitlab.xiph.org/xiph/opus
- `tremor`: the Vorbis decoder for integers (commit 820fb323), https://gitlab.xiph.org/xiph/tremor,
  with `bitwise.c`, `ogg/ogg.h` and `ogg/os_types.h` of libogg 1.3.6 (commit be05b13e)

Our own files are `mp3.c`, `opus.c` and `vorbis.c`, the interface for Rust, and `tremor/ogg/config_types.h`.

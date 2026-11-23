# aptX encoder

`freeaptx.c`, `freeaptx.h` and `COPYING` come from [libfreeaptx](https://github.com/regularhunter/libfreeaptx), commit `476e2d56b0374c643c50bc37ab5cfee3012e2144`. The library uses LGPL 2.1 or later. OpenLDAC loads it as a separate DLL. Build a compatible DLL with Zig and `exports.def` to use a modified library. Running playback setup installs the DLL from the current bundle.

# ParticleSim

A falling-sand and water simulation that uses Z's C bindings for raylib.

Put `zc` on `PATH` with its standard library installed or bundled. Install
raylib's development files (`raylib.h` and a linkable `libraylib`) in your C
toolchain's search paths. From this directory:

```sh
zc run .
```

Paint sand with the left mouse button and water with the right. Scroll to resize
the brush.

The simulation tests build the same project and need raylib, but do not open a window:

```sh
zc test . --backend=llvm
zc test . --backend=c
```

# Real-Time Audio Spectrum Visualizer

A full real-time loop across **C**, **Z**, and **Rust**:

- **C**: [miniaudio](https://github.com/mackron/miniaudio) (`examples/lib/miniaudio` — capture,
  playback, and synth fallback) + GLFW (`glfw`) + GLAD 4.6 Core
  (`glad = 4.6`, both from the [default registry](https://github.com/wk1093/zregistry);
  fullscreen shader embedded via `@embed_str`).
- **Rust**: `cargo:rustfft` (SIMD-accelerated AVX/SSE/Neon FFT via `FftPlanner<f32>`,
  `Arc<dyn Fft<f32>>`, and zero-copy `num_complex::Complex<f32>` slices) + `cargo:symphonia`
  (FLAC / WAV / OGG / MKV decoding via `MediaSource`, `FormatReader`, and `AudioDecoder` trait
  objects).
- **Z**: owns the real-time loop, lock-free audio ring buffers, callbacks, and synth demo using
  `z::atomic`, `z::math`, `z::cstring`, and `z::string` (zero `c::` calls outside `c::main`, and no
  custom C shim), pulls PCM samples, applies a Hann window, passes the `Complex_f32[:]` slice
  straight into RustFFT, maps the magnitudes into 64 log-spaced dB bands with peak hold, and
  uploads them as OpenGL shader uniforms every frame.

## Running

Generating the OpenGL loader requires `python3` with Jinja2.

From the repository root:

```sh
# Live microphone capture (falls back to the built-in synth if no input device is available)
build/zc run examples/audio-visualizer

# Built-in synth demo
build/zc run examples/audio-visualizer -- --demo

# Decode and play a FLAC / WAV / OGG file with Symphonia
build/zc run examples/audio-visualizer -- path/to/track.flac
```

Press `Esc` or close the window to quit.

## Generic Rust Types & Trait Objects

This project uses `zc`'s automatic Rust crate bridge for both generic types and trait objects:

```ini
[deps]
rustfft = cargo:rustfft
symphonia = cargo:symphonia

[rust.rustfft]
FftPlanner = f32
num_complex::Complex = f32

[rust.symphonia]
core::audio::GenericAudioBufferRef::copy_to_vec_interleaved = f32
```

Because `num_complex::Complex<f32>` is `#[repr(C)]` with public primitive fields (`re`, `im`),
`zc` bridges it as a plain Z struct (`Complex_f32`) and passes `Complex_f32[:]` slices into
`Fft_f32::process` with zero copying.

#version 460 core

in vec2 vUv;
out vec4 FragColor;

const int NUM_BINS = 64;
const int NUM_WAVE = 128;

uniform vec2  uResolution;
uniform float uTime;
uniform float uBass;
uniform float uBins[NUM_BINS];
uniform float uPeaks[NUM_BINS];
uniform float uWave[NUM_WAVE];

vec3 spectrumColor(float t, float level) {
    vec3 low  = vec3(0.06, 0.85, 0.98);  // electric cyan
    vec3 mid  = vec3(0.55, 0.28, 1.00);  // vivid violet
    vec3 high = vec3(1.00, 0.26, 0.62);  // neon magenta
    vec3 hot  = vec3(1.00, 0.82, 0.30);  // warm amber crest

    vec3 c = (t < 0.5)
        ? mix(low, mid, t * 2.0)
        : mix(mid, high, (t - 0.5) * 2.0);
    return mix(c, hot, smoothstep(0.68, 1.0, level) * 0.65);
}

float sampleWave(float x) {
    float idx = clamp(x, 0.0, 1.0) * float(NUM_WAVE - 1);
    int i0 = int(floor(idx));
    int i1 = min(i0 + 1, NUM_WAVE - 1);
    float f = fract(idx);
    return mix(uWave[i0], uWave[i1], f);
}

void main() {
    vec2 uv = vUv;
    float aspect = uResolution.x / max(uResolution.y, 1.0);

    // Midnight studio backdrop with bass-reactive ambient halo.
    vec2 c = (uv - vec2(0.5, 0.34)) * vec2(aspect, 1.0);
    float radial = exp(-dot(c, c) * 1.9);
    vec3 bg = mix(vec3(0.020, 0.024, 0.045), vec3(0.055, 0.065, 0.120), radial);
    bg += vec3(0.04, 0.10, 0.22) * radial * uBass * 1.35;

    // Subtle horizontal dB grid lines inside the spectrum area.
    const float baseY = 0.24;
    const float maxH  = 0.60;
    const float padX  = 0.045;
    float areaW = 1.0 - padX * 2.0;

    if (uv.x >= padX && uv.x <= 1.0 - padX && uv.y >= baseY && uv.y <= baseY + maxH) {
        float gy = (uv.y - baseY) / maxH;
        float gridLine = 1.0 - smoothstep(0.0, 0.014, 0.5 - abs(fract(gy * 4.0) - 0.5));
        bg += vec3(0.06, 0.09, 0.15) * gridLine * 0.55;
    }

    vec3 col = bg;

    // Spectrum bars + mirror reflection + peak hold caps.
    if (uv.x >= padX && uv.x <= 1.0 - padX) {
        float bx = (uv.x - padX) / areaW * float(NUM_BINS);
        int bin = clamp(int(floor(bx)), 0, NUM_BINS - 1);
        float cell = fract(bx);
        float t = (float(bin) + 0.5) / float(NUM_BINS);

        float val  = clamp(uBins[bin], 0.0, 1.0);
        float peak = clamp(uPeaks[bin], 0.0, 1.0);
        float barMask = smoothstep(0.08, 0.18, cell) * (1.0 - smoothstep(0.82, 0.92, cell));

        // Soft horizontal glow behind active bars.
        float relY = (uv.y - baseY) / maxH;
        vec3 baseCol = spectrumColor(t, max(val, relY));

        if (relY >= 0.0 && relY <= 1.05) {
            float barH = max(val, 0.008);
            float inside = step(relY, barH) * barMask;

            // Segmented LED look with gentle vertical brightening toward top.
            float seg = 0.78 + 0.22 * smoothstep(0.08, 0.35, fract(relY * 26.0));
            float grad = 0.42 + 0.88 * pow(clamp(relY / max(barH, 0.01), 0.0, 1.0), 1.4);
            col += baseCol * inside * seg * grad * 1.15;

            // Vertical bloom halo around the bar crest.
            float distTop = relY - barH;
            float glow = exp(-abs(distTop) * 18.0) * val * barMask;
            col += baseCol * glow * 0.48;

            // Crisp floating peak-hold cap.
            float cap = (1.0 - smoothstep(0.002, 0.016, abs(relY - peak))) * barMask * step(0.02, peak);
            col += mix(baseCol, vec3(1.0), 0.55) * cap * 1.3;
        } else if (relY < 0.0 && relY > -0.34) {
            // Mirrored floor reflection.
            float mr = -relY / 0.55;
            float refl = step(mr, val) * barMask;
            float fade = exp(-(-relY) * 10.5);
            col += baseCol * refl * fade * 0.34;
        }
    }

    // Crisp baseline horizon rule.
    float horizon = 1.0 - smoothstep(0.0005, 0.0035, abs(uv.y - baseY));
    col += mix(vec3(0.18, 0.30, 0.46), vec3(0.55, 0.85, 1.0), uBass) * horizon * 0.85;

    // Live oscilloscope waveform gliding above the spectrum.
    float waveY = 0.86 + sampleWave((uv.x - padX) / areaW) * 0.14;
    if (uv.x >= padX && uv.x <= 1.0 - padX) {
        float d = abs(uv.y - waveY);
        float core = 1.0 - smoothstep(0.0008, 0.0045, d);
        float halo = exp(-d * 65.0);
        vec3 wc = mix(vec3(0.20, 0.95, 1.0), vec3(1.0, 0.45, 0.85), uv.x);
        col += wc * (core * 0.95 + halo * 0.38);
    }

    // Gentle filmic tone curve + subtle vignette.
    col = col / (1.0 + col * 0.28);
    vec2 vig = uv * 2.0 - 1.0;
    col *= 1.0 - 0.18 * dot(vig, vig);
    col = pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2));

    FragColor = vec4(col, 1.0);
}

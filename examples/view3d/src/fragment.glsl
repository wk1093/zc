#version 460 core

struct Material {
    vec3 ambient;
    vec3 diffuse;
    vec3 specular;
    vec3 emissive;
    float shininess;
    float opacity;
};

in vec3 ViewPos;
in vec3 ViewNormal;
out vec4 FragColor;

uniform Material material;

// Light directions (towards the light) in view space, so the lighting follows the camera.
const vec3 KEY_DIR = normalize(vec3(-0.5, 0.7, 0.6));
const vec3 FILL_DIR = vec3(0.0, 0.0, 1.0);
const vec3 RIM_DIR = normalize(vec3(0.6, -0.2, -0.8));
const vec3 KEY_COLOR = vec3(0.85, 0.82, 0.78);
const vec3 FILL_COLOR = vec3(0.30, 0.32, 0.36);
const vec3 RIM_COLOR = vec3(0.25, 0.27, 0.30);
const vec3 SKY = vec3(0.20, 0.21, 0.24);
const vec3 GROUND = vec3(0.07, 0.06, 0.06);

vec3 to_linear(vec3 c) { return pow(c, vec3(2.2)); }

vec3 light(vec3 dir, vec3 color, vec3 n, vec3 v, vec3 albedo, vec3 spec) {
    float ndl = max(dot(n, dir), 0.0);
    if (ndl <= 0.0) {
        return vec3(0.0);
    }
    vec3 h = normalize(dir + v);
    float s = material.shininess;
    // Normalised Blinn-Phong: wider highlights are dimmer, so shininess doesn't change total energy.
    float highlight = pow(max(dot(n, h), 0.0), s) * (s + 8.0) / 25.13;
    return color * ndl * (albedo + spec * highlight);
}

void main() {
    vec3 n = normalize(ViewNormal);
    vec3 v = normalize(-ViewPos);
    // Two-sided: light the side facing the camera, whatever the winding or normal direction.
    if (dot(n, v) < 0.0) {
        n = -n;
    }

    vec3 albedo = to_linear(material.diffuse);
    vec3 spec = to_linear(material.specular);

    vec3 color = to_linear(material.emissive);
    color += mix(GROUND, SKY, n.y * 0.5 + 0.5) * albedo;
    color += 0.05 * to_linear(material.ambient) * albedo;
    color += light(KEY_DIR, KEY_COLOR, n, v, albedo, spec);
    color += light(FILL_DIR, FILL_COLOR, n, v, albedo, spec);
    color += light(RIM_DIR, RIM_COLOR, n, v, albedo, spec);

    // Reinhard tone mapping, then back to sRGB.
    color = color / (color + vec3(1.0));
    color = pow(color * 1.6, vec3(1.0 / 2.2));
    FragColor = vec4(clamp(color, 0.0, 1.0), material.opacity);
}

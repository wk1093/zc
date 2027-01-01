#version 460 core

in vec3 FragPos;
in vec3 Normal;
out vec4 FragColor;

void main() {
    // some basic lighting, basically just make it so different faces have different brightness based on their orientation
    vec3 norm = normalize(Normal);
    vec3 lightDir = normalize(vec3(0.0, 0.0, 1.0)); // directional light coming from the front
    float diff = max(dot(norm, lightDir), 0.0);
    vec3 diffuse = diff * vec3(1.0); // white light
    vec3 ambient = 0.2 * vec3(1.0);
    vec3 result = ambient + diffuse;
    FragColor = vec4(result, 1.0);
}

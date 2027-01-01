#version 460 core
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;

// Lighting happens in view space, where the camera sits at the origin.
out vec3 ViewPos;
out vec3 ViewNormal;

uniform mat4 model;
uniform mat4 view;
uniform mat4 projection;

void main() {
    mat4 modelView = view * model;
    vec4 pos = modelView * vec4(aPos, 1.0);
    ViewPos = pos.xyz;
    // The model matrix only rotates, translates and scales uniformly, so its upper 3x3 is a valid normal matrix.
    ViewNormal = mat3(modelView) * aNormal;
    gl_Position = projection * pos;
}

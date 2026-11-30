#version 330

#moj_import <sunrise:pipeline_sprite.glsl>

in vec2 texCoord0;
in vec4 vertexColor;
out vec4 fragColor;

void main() {
    fragColor = sampleSprite(texCoord0) * vertexColor;
}

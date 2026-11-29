// stdin is mono 16 kHz PCM from FFmpeg. Match game::reference in src/game.rs.
#include <stdint.h>
#include <math.h>
#include <stdio.h>

int main(void) {
    int16_t pcm[1024];
    size_t frame = 0;
    while (fread(pcm, sizeof(*pcm), 1024, stdin) == 1024) {
        float samples[1024], power = 0;
        for (int i = 0; i < 1024; ++i) {
            samples[i] = pcm[i] / 32768.0f;
            power += samples[i] * samples[i];
        }
        if (sqrtf(power / 1024) > 0.004f) {
            float difference[290], cumulative = 0;
            for (int lag = 1; lag < 290; ++lag) {
                float sum = 0;
                for (int i = 0; i < 512; ++i) {
                    float delta = samples[i] - samples[i + lag];
                    sum += delta * delta;
                }
                cumulative += sum;
                difference[lag] = cumulative > 0 ? sum * lag / cumulative : 1;
            }
            for (int lag = 13; lag < 289; ++lag) {
                if (difference[lag] < 0.15f && difference[lag] <= difference[lag + 1]) {
                    printf("%.15g %.9g\n", (frame + 0.5) * 0.064, 16000.0f / lag);
                    break;
                }
            }
        }
        ++frame;
    }
    return ferror(stdin) || fflush(stdout) == EOF;
}

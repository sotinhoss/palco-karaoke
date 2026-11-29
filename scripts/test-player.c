#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <time.h>

typedef struct Player Player;
extern Player *palco_open(void);
extern void palco_close(Player *player);
extern int palco_command(Player *player, const char **args);
extern double palco_number(Player *player, const char *property);
extern int palco_frame(Player *player, unsigned int *pixels, int width, int height);

static unsigned int pixels[320 * 180];
static const struct timespec delay = {0, 16000000L};

static int wait_for_aid(Player *player, int expected) {
    for (int i = 0; i < 180; ++i) {
        palco_frame(player, pixels, 320, 180);
        if ((int)palco_number(player, "aid") == expected) return 1;
        nanosleep(&delay, NULL);
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    Player *player = palco_open();
    if (!player) return 3;
    const char *null_audio[] = {"set", "ao", "null", NULL};
    const char *pause[] = {"set", "pause", "yes", NULL};
    const char *load[] = {"loadfile", argv[1], "replace", NULL};
    const char *add[] = {"audio-add", argv[2], "select", NULL};
    const char *original[] = {"set", "aid", "1", NULL};
    const char *instrumental[] = {"set", "aid", "2", NULL};
    palco_command(player, null_audio);
    palco_command(player, pause);
    palco_command(player, load);
    int ok = wait_for_aid(player, 1);
    double before = palco_number(player, "time-pos");
    palco_command(player, add);
    ok &= wait_for_aid(player, 2);
    palco_command(player, original);
    ok &= wait_for_aid(player, 1);
    palco_command(player, instrumental);
    ok &= wait_for_aid(player, 2);
    double after = palco_number(player, "time-pos");
    palco_close(player);
    if (!ok || before < 0 || after - before > 0.1 || before - after > 0.1) {
        fprintf(stderr, "Falha na alternância de faixas: %.3f → %.3f\n", before, after);
        return 1;
    }
    return 0;
}

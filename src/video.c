#include <mpv/client.h>
#include <mpv/render.h>
#include <stdlib.h>

typedef struct {
    mpv_handle *mpv;
    mpv_render_context *render;
} Player;

Player *palco_open(void) {
    Player *p = calloc(1, sizeof(*p));
    if (!p) return NULL;
    p->mpv = mpv_create();
    if (!p->mpv) { free(p); return NULL; }
    mpv_set_option_string(p->mpv, "vo", "libmpv");
#ifdef __APPLE__
    mpv_set_option_string(p->mpv, "hwdec", "videotoolbox-copy");
#else
    mpv_set_option_string(p->mpv, "hwdec", "vaapi-copy");
#endif
    mpv_set_option_string(p->mpv, "load-scripts", "no");
    mpv_set_option_string(p->mpv, "ytdl", "no");
    mpv_set_option_string(p->mpv, "autoload-files", "no");
    mpv_set_option_string(p->mpv, "volume-max", "100");
    mpv_render_param params[] = {{MPV_RENDER_PARAM_API_TYPE, "sw"}, {0, NULL}};
    if (mpv_initialize(p->mpv) < 0 ||
        mpv_render_context_create(&p->render, p->mpv, params) < 0) {
        mpv_terminate_destroy(p->mpv);
        free(p);
        return NULL;
    }
    return p;
}

void palco_close(Player *p) {
    mpv_render_context_free(p->render);
    mpv_terminate_destroy(p->mpv);
    free(p);
}

int palco_command(Player *p, const char **args) {
    return mpv_command_async(p->mpv, 1, args);
}

double palco_number(Player *p, const char *name) {
    double value = -1;
    if (mpv_get_property(p->mpv, name, MPV_FORMAT_DOUBLE, &value) < 0) return -1;
    return value;
}

int palco_end(Player *p) {
    int result = 0;
    for (;;) {
        mpv_event *event = mpv_wait_event(p->mpv, 0);
        if (event->event_id == MPV_EVENT_NONE) return result;
        if (event->event_id == MPV_EVENT_END_FILE) {
            mpv_event_end_file *end = event->data;
            if (end->reason == MPV_END_FILE_REASON_EOF) result = 1;
            if (end->reason == MPV_END_FILE_REASON_ERROR) result = -1;
        }
    }
}

int palco_frame(Player *p, unsigned int *pixels, int width, int height) {
    if (!(mpv_render_context_update(p->render) & MPV_RENDER_UPDATE_FRAME)) return 0;
    int size[] = {width, height};
    size_t stride = (size_t)width * 4;
    int block = 0;
    mpv_render_param params[] = {
        {MPV_RENDER_PARAM_SW_SIZE, size},
        {MPV_RENDER_PARAM_SW_FORMAT, "rgb0"},
        {MPV_RENDER_PARAM_SW_STRIDE, &stride},
        {MPV_RENDER_PARAM_SW_POINTER, pixels},
        {MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME, &block},
        {0, NULL}
    };
    return mpv_render_context_render(p->render, params) >= 0;
}

#include <assert.h>
#include "shadowless_overlay.c"

static const uint8_t *pixel(const overlay_media *media, unsigned int buffer, size_t x, size_t y) {
    return &media->pixels[buffer][4 * (y * media->widths[buffer] + x)];
}

static FILE *scene_with(const char *png, const char *gif) {
    FILE *file = tmpfile();
    assert(file);
    fputs("SL1\n", file);
    if(png && gif) {
        fprintf(file, "1000\t3000\t2000\t3000\t100\t%s\n", png);
        fprintf(file, "6000\t3000\t2000\t3000\t100\t%s\n", gif);
        fputs("0\t0\t2500\t2500\t100\t/missing.png\n", file);
    }
    rewind(file);
    return file;
}

int main(int argc, char **argv) {
    assert(argc == 3);
    shadowless_overlay overlay = {.frames_lock = PTHREAD_MUTEX_INITIALIZER};
    FILE *scene = scene_with(argv[1], argv[2]);
    load_scene(&overlay, scene);
    fclose(scene);
    assert(shadowless_overlay_active(&overlay) && shadowless_overlay_is_damaged(&overlay));
    assert(overlay.count == 2);
    overlay_media *png = overlay.layers[0].media, *gif = overlay.layers[1].media;
    assert(!png->animated && gif->animated);
    assert(png->widths[0] == 64 && png->heights[0] == 32);
    assert(memcmp(pixel(png, 0, 4, 4), (uint8_t[]){255, 0, 255, 255}, 4) == 0);
    assert(memcmp(pixel(png, 0, 30, 4), (uint8_t[]){128, 0, 128, 128}, 4) == 0);
    assert(memcmp(pixel(png, 0, 58, 4), (uint8_t[]){0, 0, 0, 0}, 4) == 0);
    assert(memcmp(pixel(png, 0, 4, 27), (uint8_t[]){0, 0, 255, 255}, 4) == 0);
    float rect[4];
    fit_rect(&overlay.layers[0], 1280, 720, 64, 32, rect);
    assert(fabs(rect[0] - (-.8f)) < .001);
    const float width = (rect[2] - rect[0]) * 1280;
    const float height = (rect[3] - rect[1]) * 720;
    assert(fabs(width / height - 2.0f) < .001);

    int changes = 0;
    bool was_cyan = pixel(gif, 0, 4, 4)[2] > 200;
    assert(!was_cyan);
    for(int i = 0; i < 14; ++i) {
        int64_t duration;
        assert(media_read(gif, 1, &duration));
        assert(duration == 200000);
        const uint8_t *color = pixel(gif, 1, 4, 4);
        assert(color[1] > 245 && color[3] == 255 && pixel(gif, 1, 60, 4)[3] == 0);
        const bool cyan = color[2] > 200;
        changes += cyan != was_cyan;
        was_cyan = cyan;
    }
    assert(changes >= 5);

    scene = scene_with(argv[1], argv[2]);
    load_scene(&overlay, scene);
    fclose(scene);
    assert(overlay.layers[0].media == png && overlay.layers[1].media == gif);
    shadowless_overlay_clear_damage(&overlay);
    assert(!shadowless_overlay_is_damaged(&overlay));
    scene = scene_with(NULL, NULL);
    load_scene(&overlay, scene);
    fclose(scene);
    assert(!shadowless_overlay_active(&overlay) && shadowless_overlay_is_damaged(&overlay));
    pthread_mutex_destroy(&overlay.frames_lock);
    return 0;
}

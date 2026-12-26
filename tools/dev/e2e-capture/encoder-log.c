#include <libavutil/log.h>

/* NVENC reports successful initialization at AV_LOG_VERBOSE. */
__attribute__((constructor))
static void enable_encoder_logging(void) {
    av_log_set_level(AV_LOG_VERBOSE);
}

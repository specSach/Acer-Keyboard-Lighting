#include <stddef.h>
#include <stdint.h>
#include <turbojpeg.h>
#include <webp/decode.h>
#include <libswscale/swscale.h>
#include <dlfcn.h>
#include <pthread.h>

// Only an uncached WebP needs swscale. Loading it at startup also maps
// libavutil and the video drivers for every key-light and status command.
// Match the exact build-time ABI; decode() falls back to ffmpeg if absent.
#define STRINGIFY_(v) #v
#define STRINGIFY(v) STRINGIFY_(v)
static pthread_once_t scaler_once = PTHREAD_ONCE_INIT;
static __typeof__(&sws_getContext) create_scaler;
static __typeof__(&sws_scale) scale_rows;
static __typeof__(&sws_freeContext) free_scaler;

static void init_scaler(void) {
    void *lib = dlopen("libswscale.so." STRINGIFY(LIBSWSCALE_VERSION_MAJOR), RTLD_NOW | RTLD_LOCAL);
    if (!lib) return;
    create_scaler = dlsym(lib, "sws_getContext");
    scale_rows = dlsym(lib, "sws_scale");
    free_scaler = dlsym(lib, "sws_freeContext");
}

static int scale(WebPDecoderConfig *config, uint8_t *rgb, int width, int height) {
    const WebPYUVABuffer *yuv = &config->output.u.YUVA;
    const uint8_t *src[] = {yuv->y, yuv->u, yuv->v, NULL};
    int strides[] = {yuv->y_stride, yuv->u_stride, yuv->v_stride, 0};
    enum AVPixelFormat format = AV_PIX_FMT_YUV420P;
    if (config->output.colorspace == MODE_BGRA) {
        format = AV_PIX_FMT_BGRA;
        src[0] = config->output.u.RGBA.rgba;
        src[1] = src[2] = NULL;
        strides[0] = config->output.u.RGBA.stride;
        strides[1] = strides[2] = 0;
    }
    uint8_t *dst[] = {rgb, NULL, NULL, NULL};
    int step[] = {width * 3, 0, 0, 0};
    pthread_once(&scaler_once, init_scaler);
    if (!create_scaler || !scale_rows || !free_scaler) return 0;
    struct SwsContext *s = create_scaler(config->input.width, config->input.height, format,
                                          width, height, AV_PIX_FMT_RGB24, SWS_AREA, NULL, NULL, NULL);
    if (!s)
        return 0;
    int rows = scale_rows(s, src, strides, 0, config->input.height, dst, step);
    free_scaler(s);
    return rows == height;
}

// Keep intermediate buffers bounded. Unsupported, animated or very large
// images go through the external decoder with its own deadline.
int kbd_webp(const uint8_t *input, size_t size, uint8_t *pixels, uint8_t *rgb, int *width, int *height) {
    WebPDecoderConfig config;
    if (!WebPInitDecoderConfig(&config) || WebPGetFeatures(input, size, &config.input) != VP8_STATUS_OK ||
        config.input.has_animation || (config.input.format != 1 && config.input.format != 2) ||
        (int64_t)config.input.width * config.input.height > (config.input.format == 1 ? 16000000 : 9000000))
        return 0;
    const int w = config.input.width, h = config.input.height;
    *width = w * 432 > h * 768 ? 768 : w * 432 / h;
    *height = w * 432 > h * 768 ? h * 768 / w : 432;
    if (*width < 96 || *height < 54)
        return 0;
    // Display-only thumbnail: the exact palette is already cached. Decode
    // directly into the caller's bounded RGB surface instead of allocating
    // full-resolution planes and scaling a second time.
    if (!pixels && rgb) {
        config.options.use_scaling = 1;
        config.options.scaled_width = *width;
        config.options.scaled_height = *height;
        config.output.colorspace = MODE_RGB;
        config.output.is_external_memory = 1;
        config.output.u.RGBA.rgba = rgb;
        config.output.u.RGBA.stride = *width * 3;
        config.output.u.RGBA.size = (size_t)*width * *height * 3;
        const int ok = WebPDecode(input, size, &config) == VP8_STATUS_OK;
        WebPFreeDecBuffer(&config.output);
        return ok;
    }
    config.output.colorspace = config.input.format == 1 ? MODE_YUV : MODE_BGRA;
    const int ok = WebPDecode(input, size, &config) == VP8_STATUS_OK && scale(&config, pixels, 96, 54) &&
                   (!rgb || scale(&config, rgb, *width, *height));
    WebPFreeDecBuffer(&config.output);
    return ok;
}

size_t kbd_thumbnail(const uint8_t *rgb, int width, int height, uint8_t *jpeg, unsigned long capacity) {
    tjhandle encoder = tjInitCompress();
    if (!encoder)
        return 0;
    unsigned long length = capacity;
    int ok = capacity >= tjBufSize(width, height, TJSAMP_420) &&
             tjCompress2(encoder, rgb, width, 0, height, TJPF_RGB, &jpeg, &length, TJSAMP_420, 86,
                         TJFLAG_NOREALLOC) == 0;
    tjDestroy(encoder);
    return ok ? length : 0;
}

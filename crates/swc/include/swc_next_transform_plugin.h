#ifndef SWC_NEXT_TRANSFORM_PLUGIN_H
#define SWC_NEXT_TRANSFORM_PLUGIN_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#if defined(_WIN32)
#define SWC_NEXT_PLUGIN_EXPORT __declspec(dllexport)
#else
#define SWC_NEXT_PLUGIN_EXPORT __attribute__((visibility("default")))
#endif

#define SWC_NEXT_TRANSFORM_PLUGIN_ABI_VERSION 2
#define SWC_NEXT_STAGE_AFTER_PARSE 1u
#define SWC_NEXT_STAGE_BEFORE_CODEGEN 2u

typedef struct SwcNextTransformContext SwcNextTransformContext;

typedef struct {
  const uint8_t *ptr;
  size_t len;
} SwcNextBytes;

typedef struct {
  uint32_t abi_version;
  uint32_t _reserved;
  uint64_t native_abi_fingerprint;
  size_t size;
  uint8_t *(*alloc)(size_t size, size_t align);
  uint8_t *(*alloc_zeroed)(size_t size, size_t align);
  void (*dealloc)(uint8_t *ptr, size_t size, size_t align);
  uint8_t *(*realloc)(uint8_t *ptr, size_t old_size, size_t align, size_t new_size);
  SwcNextBytes (*config)(SwcNextTransformContext *context);
  SwcNextBytes (*filename)(SwcNextTransformContext *context);
  uint32_t (*stage)(SwcNextTransformContext *context);
  void *(*ast_ctx)(SwcNextTransformContext *context);
  void (*mark_modified)(SwcNextTransformContext *context);
  void (*set_error)(SwcNextTransformContext *context, const uint8_t *ptr,
                    size_t len);
  uint64_t (*clock_ns)(void);
  void (*record_logic_ns)(uint64_t duration);
  void (*record_edits)(uint64_t count);
} SwcNextHostApi;

typedef int32_t (*SwcNextTransformFn)(const SwcNextHostApi *api,
                                      SwcNextTransformContext *context);

SWC_NEXT_PLUGIN_EXPORT int32_t
swc_next_plugin_init_v2(const SwcNextHostApi *api, SwcNextTransformFn *transform);

#ifdef __cplusplus
}
#endif

#endif

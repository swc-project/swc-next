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

#define SWC_NEXT_TRANSFORM_PLUGIN_ABI_VERSION 1

typedef struct SwcNextTransformContext SwcNextTransformContext;

typedef struct {
  uint32_t start;
  uint32_t end;
  double value;
} SwcNextNumericLiteral;

typedef struct {
  size_t index;
  double value;
} SwcNextNumericEdit;

typedef struct {
  uint32_t abi_version;
  size_t size;
  size_t (*numeric_literals)(SwcNextTransformContext *context,
                             const SwcNextNumericLiteral **literals);
  int32_t (*replace_numeric_literals)(SwcNextTransformContext *context,
                                      const SwcNextNumericEdit *edits,
                                      size_t count);
  size_t (*ast_snapshot)(SwcNextTransformContext *context, const uint8_t **bytes);
  int32_t (*submit_edits)(SwcNextTransformContext *context, const uint8_t *bytes,
                          size_t size);
  uint64_t (*clock_ns)(void);
  void (*record_logic_ns)(uint64_t duration);
} SwcNextHostApi;

typedef int32_t (*SwcNextTransformFn)(const SwcNextHostApi *api,
                                      SwcNextTransformContext *context);

SWC_NEXT_PLUGIN_EXPORT int32_t
swc_next_plugin_init_v1(const SwcNextHostApi *api, SwcNextTransformFn *transform);

#ifdef __cplusplus
}
#endif

#endif

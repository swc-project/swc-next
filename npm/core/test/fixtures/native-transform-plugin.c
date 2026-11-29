#include "swc_next_transform_plugin.h"
#include <math.h>
#include <stdlib.h>

#ifndef FIXTURE_ABI_VERSION
#define FIXTURE_ABI_VERSION SWC_NEXT_TRANSFORM_PLUGIN_ABI_VERSION
#endif

static int32_t transform(const SwcNextHostApi *api, SwcNextTransformContext *context) {
  const SwcNextNumericLiteral *literals = NULL;
  size_t count = api->numeric_literals(context, &literals);
  if (count == 0) return literals == NULL ? 0 : 2;

  SwcNextNumericEdit *edits = malloc(count * sizeof(*edits));
  if (edits == NULL) return 3;
  for (size_t index = 0; index < count; ++index) {
    if (literals[index].start >= literals[index].end) {
      free(edits);
      return 4;
    }
    edits[index] = (SwcNextNumericEdit){ index, literals[index].value + 1 };
  }
  api->replace_numeric_literals(context, edits, count);
  free(edits);

  if (literals[0].value == 98) {
    SwcNextNumericEdit invalid = { count, 42 };
    api->replace_numeric_literals(context, &invalid, 1);
  }
  if (literals[0].value == 99) {
    SwcNextNumericEdit invalid = { 0, NAN };
    api->replace_numeric_literals(context, &invalid, 1);
  }
  return literals[0].value == 100 ? 5 : 0;
}

#ifdef FIXTURE_MISSING_INIT
SWC_NEXT_PLUGIN_EXPORT int32_t not_a_plugin(void) { return 0; }
#else
int32_t swc_next_plugin_init_v1(const SwcNextHostApi *api, SwcNextTransformFn *out) {
  if (api->abi_version != FIXTURE_ABI_VERSION ||
      api->size < offsetof(SwcNextHostApi, replace_numeric_literals) +
                    sizeof(api->replace_numeric_literals)) return 1;
  *out = transform;
  return 0;
}
#endif

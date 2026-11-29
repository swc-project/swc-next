#include "swc_next_transform_plugin.h"

#ifdef FIXTURE_MISSING_INIT
SWC_NEXT_PLUGIN_EXPORT int32_t not_a_plugin(void) { return 0; }
#else
int32_t swc_next_plugin_init_v2(const SwcNextHostApi *api, SwcNextTransformFn *out) {
  (void)api;
  (void)out;
  return 1;
}
#endif

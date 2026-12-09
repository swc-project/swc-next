/** Encode the complete JS minify configuration. The returned scratch buffer
 * is valid until the next call. Option getters and Proxy traps must not reenter
 * this encoder, including via any minifySync entry point.
 * Internal API/format, not covered by semver. Use a matching SWC Next binding.
 */
export declare function encodeMinifyApiOptions(
  options: object | null | undefined,
): Uint8Array;

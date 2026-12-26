#[cfg(not(target_family = "wasm"))]
use napi::bindgen_prelude::{Buffer, FromNapiValue, ToNapiValue, TypeName, ValidateNapiValue};
#[cfg(not(target_family = "wasm"))]
use napi::sys;

#[doc(hidden)]
pub mod private {
    pub trait Sealed {}
}

/// A value supported directly by the bridge transport.
pub trait BridgeWire: private::Sealed {}

/// Decode a bridge wire value into a semantic API input.
pub trait BridgeDecode: Sized {
    type Wire: BridgeWire;

    fn decode(value: Self::Wire) -> Option<Self>;
}

/// Decode an optional input from a wire value that also represents absence.
///
/// Implemented on the input type so it can live outside this crate.
pub trait BridgeDecodeOptional: Sized {
    type Wire: BridgeWire;

    fn decode_optional(value: Self::Wire) -> Option<Option<Self>>;
}

impl<T: BridgeDecodeOptional> BridgeDecode for Option<T> {
    type Wire = T::Wire;

    fn decode(value: Self::Wire) -> Option<Self> {
        T::decode_optional(value)
    }
}

/// Encode a semantic API output as a bridge wire value.
pub trait BridgeEncode {
    type Wire: BridgeWire;

    fn encode(self) -> Self::Wire;
}

macro_rules! identity_wire {
    ($($ty:ty),* $(,)?) => {
        $(
            impl private::Sealed for $ty {}
            impl BridgeWire for $ty {}

            impl BridgeDecode for $ty {
                type Wire = Self;

                fn decode(value: Self::Wire) -> Option<Self> {
                    Some(value)
                }
            }

            impl BridgeEncode for $ty {
                type Wire = Self;

                fn encode(self) -> Self::Wire {
                    self
                }
            }
        )*
    };
}

identity_wire!((), u32, i32, f64, bool, String, Vec<u8>, Vec<u32>);

/// Map a logical bridge wire value to the type exposed through N-API.
#[cfg(not(target_family = "wasm"))]
#[doc(hidden)]
pub trait NativeAbi: BridgeWire {
    type Abi: FromNapiValue + ToNapiValue + TypeName + ValidateNapiValue;

    fn from_native(value: Self::Abi) -> Self;
    fn into_native(self) -> Self::Abi;
}

#[cfg(not(target_family = "wasm"))]
macro_rules! identity_native_abi {
    ($($ty:ty),* $(,)?) => {
        $(
            impl NativeAbi for $ty {
                type Abi = Self;

                fn from_native(value: Self::Abi) -> Self {
                    value
                }

                fn into_native(self) -> Self::Abi {
                    self
                }
            }
        )*
    };
}

#[cfg(not(target_family = "wasm"))]
identity_native_abi!((), u32, i32, f64, bool);

/// Shared, call-scoped access to a JavaScript buffer.
///
/// Only use the bytes during the synchronous native call. The backing store must
/// remain attached and immutable for the duration of the borrow. Unlike
/// `BufferSlice`, this input never constructs an exclusive slice, so overlapping
/// read-only inputs may share the same backing store.
#[cfg(not(target_family = "wasm"))]
#[doc(hidden)]
pub struct NativeBytes<'env>(&'env [u8]);

#[cfg(not(target_family = "wasm"))]
impl TypeName for NativeBytes<'_> {
    fn type_name() -> &'static str {
        <Buffer as TypeName>::type_name()
    }

    fn value_type() -> napi::ValueType {
        <Buffer as TypeName>::value_type()
    }
}

#[cfg(not(target_family = "wasm"))]
impl ValidateNapiValue for NativeBytes<'_> {
    unsafe fn validate(
        env: sys::napi_env,
        value: sys::napi_value,
    ) -> napi::Result<sys::napi_value> {
        unsafe { <Buffer as ValidateNapiValue>::validate(env, value) }
    }
}

#[cfg(not(target_family = "wasm"))]
impl FromNapiValue for NativeBytes<'_> {
    unsafe fn from_napi_value(env: sys::napi_env, value: sys::napi_value) -> napi::Result<Self> {
        let mut data = std::ptr::null_mut();
        let mut length = 0;
        napi::check_status!(unsafe {
            sys::napi_get_buffer_info(env, value, &mut data, &mut length)
        })?;
        let bytes = if length == 0 {
            &[]
        } else {
            // SAFETY: N-API keeps the argument alive during this call. The
            // synchronous caller must keep its backing store attached and
            // immutable. Shared slices allow overlapping input views.
            unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) }
        };
        Ok(Self(bytes))
    }
}

#[cfg(not(target_family = "wasm"))]
impl std::ops::Deref for NativeBytes<'_> {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

/// Allocate initialized bytes owned by Node, without an external-buffer finalizer.
#[cfg(not(target_family = "wasm"))]
pub fn create_buffer(env: &napi::Env, length: usize) -> napi::Result<Buffer> {
    let mut data = std::ptr::null_mut();
    let mut value = std::ptr::null_mut();
    napi::check_status!(unsafe {
        sys::napi_create_buffer(env.raw(), length, &mut data, &mut value)
    })?;
    if length != 0 {
        // Initialize before exposing the bytes as a Rust slice. Node's buffer
        // allocator does not promise initialized memory.
        unsafe { std::ptr::write_bytes(data.cast::<u8>(), 0, length) };
    }
    // The reference keeps the buffer alive while native code fills it. Returning
    // this Buffer reuses its JS handle rather than creating an external buffer.
    unsafe { Buffer::from_napi_value(env.raw(), value) }
}

/// A call-scoped N-API Buffer handle returned directly in the active handle scope
/// without creating and deleting a persistent `napi_ref`.
#[cfg(not(target_family = "wasm"))]
#[doc(hidden)]
pub struct RawBuffer(sys::napi_value);

#[cfg(not(target_family = "wasm"))]
impl ToNapiValue for RawBuffer {
    unsafe fn to_napi_value(_env: sys::napi_env, value: Self) -> napi::Result<sys::napi_value> {
        Ok(value.0)
    }
}

/// Allocate uninitialized bytes owned by Node and initialize them via `fill`
/// before returning the handle directly to JavaScript.
///
/// # Safety
///
/// `fill` must initialize all `length` bytes starting at the provided pointer
/// before returning (when `length != 0`).
#[cfg(not(target_family = "wasm"))]
pub unsafe fn create_buffer_uninit(
    env: &napi::Env,
    length: usize,
    fill: impl FnOnce(*mut u8),
) -> napi::Result<RawBuffer> {
    let mut data = std::ptr::null_mut();
    let mut value = std::ptr::null_mut();
    napi::check_status!(unsafe {
        sys::napi_create_buffer(env.raw(), length, &mut data, &mut value)
    })?;
    if length != 0 {
        fill(data.cast::<u8>());
    }
    Ok(RawBuffer(value))
}

/// An owned string with bounded conversion scratch space at the N-API boundary.
#[cfg(not(target_family = "wasm"))]
#[doc(hidden)]
pub struct NativeString(String);

#[cfg(not(target_family = "wasm"))]
impl TypeName for NativeString {
    fn type_name() -> &'static str {
        <String as TypeName>::type_name()
    }

    fn value_type() -> napi::ValueType {
        <String as TypeName>::value_type()
    }
}

#[cfg(not(target_family = "wasm"))]
impl ValidateNapiValue for NativeString {}

#[cfg(not(target_family = "wasm"))]
impl FromNapiValue for NativeString {
    unsafe fn from_napi_value(
        env: napi::sys::napi_env,
        value: napi::sys::napi_value,
    ) -> napi::Result<Self> {
        const DIRECT_BUFFER_SIZE: usize = 4096;
        const MAX_UTF16_BYTES: usize = 4 * 1024 * 1024;
        // Keep napi-rs' detailed type errors and exception handling.
        let fallback = || unsafe { String::from_napi_value(env, value) }.map(Self);
        let mut units = 0;
        let status = unsafe {
            sys::napi_get_value_string_utf16(env, value, std::ptr::null_mut(), 0, &mut units)
        };
        if status != sys::Status::napi_ok || units >= MAX_UTF16_BYTES / size_of::<u16>() {
            return fallback();
        }

        // Short strings need no byte-length query. Even an unpaired surrogate
        // needs at most three UTF-8 bytes, plus one terminator for the string.
        let capacity = if units <= (DIRECT_BUFFER_SIZE - 1) / 3 {
            units * 3 + 1
        } else {
            let mut byte_len = 0;
            let status = unsafe {
                sys::napi_get_value_string_utf8(env, value, std::ptr::null_mut(), 0, &mut byte_len)
            };
            if status != sys::Status::napi_ok {
                return fallback();
            }

            // Transcoding a temporary UTF-16 copy pays off on long ASCII
            // runs. Each non-ASCII scalar adds at least one byte over its
            // UTF-16 length. Use that bound without scanning the text again.
            if byte_len > units && byte_len - units <= units / 16 {
                let mut input = vec![0u16; units + 1];
                let mut written = 0;
                let status = unsafe {
                    sys::napi_get_value_string_utf16(
                        env,
                        value,
                        input.as_mut_ptr(),
                        input.len(),
                        &mut written,
                    )
                };
                if status == sys::Status::napi_ok
                    && written == units
                    && let Some(text) = decode_utf16(&input[..written], byte_len)
                {
                    return Ok(Self(text));
                }
                return fallback();
            }
            byte_len + 1
        };
        let mut bytes = Vec::<u8>::with_capacity(capacity);
        let mut written = 0;
        let status = unsafe {
            sys::napi_get_value_string_utf8(
                env,
                value,
                bytes.as_mut_ptr().cast(),
                capacity,
                &mut written,
            )
        };
        if status != sys::Status::napi_ok {
            return fallback();
        }
        // N-API initialized exactly `written` UTF-8 bytes, excluding the
        // terminator. The bound above leaves room for the complete string.
        unsafe { bytes.set_len(written) };
        Ok(Self(unsafe { String::from_utf8_unchecked(bytes) }))
    }
}

#[cfg(not(target_family = "wasm"))]
impl ToNapiValue for NativeString {
    unsafe fn to_napi_value(
        env: napi::sys::napi_env,
        value: Self,
    ) -> napi::Result<napi::sys::napi_value> {
        let value = value.0;
        if value.is_empty() {
            return unsafe { String::to_napi_value(env, value) };
        }
        let mut result = std::ptr::null_mut();
        if value.is_ascii() {
            // SAFETY: ASCII is valid Latin-1, and N-API copies the bytes before
            // returning while the source string is still alive.
            let status = unsafe {
                sys::napi_create_string_latin1(
                    env,
                    value.as_ptr().cast(),
                    value.len() as isize,
                    &mut result,
                )
            };
            napi::check_status!(status, "Failed to create Latin-1 string")?;
            return Ok(result);
        }
        if value.len() > isize::MAX as usize / size_of::<u16>() {
            return Err(napi::Error::from_reason("UTF-16 string is too large"));
        }
        let units = encode_utf16(&value);
        drop(value);
        // SAFETY: N-API copies the native-endian UTF-16 units before returning,
        // while their allocation is still alive.
        let status = unsafe {
            sys::napi_create_string_utf16(env, units.as_ptr(), units.len() as isize, &mut result)
        };
        napi::check_status!(status, "Failed to create UTF-16 string")?;
        Ok(result)
    }
}

#[cfg(not(target_family = "wasm"))]
fn decode_utf16(units: &[u16], byte_len: usize) -> Option<String> {
    let mut output = "\0".repeat(byte_len);
    let (read, written) = encoding_rs::mem::convert_utf16_to_str_partial(units, &mut output);
    (read == units.len() && written == byte_len).then_some(output)
}

#[cfg(not(target_family = "wasm"))]
fn encode_utf16(mut value: &str) -> Vec<u16> {
    // A valid UTF-8 string needs at most one UTF-16 unit per input byte.
    let mut units = Vec::with_capacity(value.len());
    let mut scratch = [0; 64];
    while let Some(chunk) = value.as_bytes().first_chunk::<64>() {
        if chunk.is_ascii() {
            // Widening a fixed array lets LLVM vectorize the ASCII copy.
            units.extend_from_slice(&chunk.map(u16::from));
            value = &value[64..];
        } else {
            let boundary = value.floor_char_boundary(64);
            let written = encoding_rs::mem::convert_str_to_utf16(&value[..boundary], &mut scratch);
            units.extend_from_slice(&scratch[..written]);
            value = &value[boundary..];
        }
    }
    let written = encoding_rs::mem::convert_str_to_utf16(value, &mut scratch);
    units.extend_from_slice(&scratch[..written]);
    units
}

#[cfg(not(target_family = "wasm"))]
impl NativeAbi for String {
    type Abi = NativeString;

    fn from_native(value: Self::Abi) -> Self {
        value.0
    }

    fn into_native(self) -> Self::Abi {
        NativeString(self)
    }
}

#[cfg(not(target_family = "wasm"))]
impl NativeAbi for Vec<u8> {
    type Abi = Buffer;

    fn from_native(value: Self::Abi) -> Self {
        value.to_vec()
    }

    fn into_native(self) -> Self::Abi {
        self.into()
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::{decode_utf16, encode_utf16};

    fn assert_decoded(units: &[u16]) {
        let expected = String::from_utf16_lossy(units);
        assert_eq!(decode_utf16(units, expected.len()).unwrap(), expected);
    }

    #[test]
    fn utf16_input() {
        assert_decoded(&[]);

        assert_decoded(&[0x61, 0, 0xe9, 0x4e2d, 0xd83d, 0xde00]);

        assert_decoded(&[0xdc00, 0xd800, 0x61, 0xd800]);

        assert!(decode_utf16(&[0xd83d, 0xde00], 3).is_none());

        assert!(decode_utf16(&[0x61], 2).is_none());
    }

    fn assert_utf16(source: &str) {
        let result = encode_utf16(source);
        let expected = source.encode_utf16().collect::<Vec<_>>();
        assert_eq!(result, expected);
    }

    #[test]
    fn utf16() {
        assert_utf16("");

        assert_utf16("ASCII\0text");

        assert_utf16("é中文😀𐐀");

        let source = "a".repeat(256);
        assert_utf16(&source);

        let source = format!("{}中😀{}", "a".repeat(63), "z".repeat(65));
        assert_utf16(&source);

        let source = format!("{}😀{}é", "a".repeat(62), "z".repeat(64));
        assert_utf16(&source);

        let source = "中文😀".repeat(64);
        assert_utf16(&source);
    }
}

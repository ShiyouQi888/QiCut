use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    mem::{offset_of, size_of, zeroed},
    path::Path,
    ptr, slice,
};

use libloading::Library;
use mediapipe::sys::{
    self, MpImageFormat, MpImagePtr, MpRunningMode, MpStatus, compat::MpBaseOptionsV35,
};

type QiCutImageCreateFromUint8Data = unsafe extern "C" fn(
    MpImageFormat,
    c_int,
    c_int,
    *const u8,
    c_int,
    *mut MpImagePtr,
    *mut *mut c_char,
) -> MpStatus;
type QiCutImageFree = unsafe extern "C" fn(MpImagePtr);
type QiCutImageGetWidth = unsafe extern "C" fn(MpImagePtr) -> c_int;
type QiCutImageGetHeight = unsafe extern "C" fn(MpImagePtr) -> c_int;
type QiCutImageGetChannels = unsafe extern "C" fn(MpImagePtr) -> c_int;
type QiCutImageGetFormat = unsafe extern "C" fn(MpImagePtr) -> MpImageFormat;
type QiCutImageIsContiguous = unsafe extern "C" fn(MpImagePtr) -> bool;
type QiCutImageDataFloat32 =
    unsafe extern "C" fn(MpImagePtr, *mut *const f32, *mut *mut c_char) -> MpStatus;
type QiCutErrorFree = unsafe extern "C" fn(*mut c_char);
type QiCutStringListFree = unsafe extern "C" fn(*mut sys::MpStringList);

type QiCutImageSegmenterCreate = unsafe extern "C" fn(
    *mut QiCutImageSegmenterOptionsV35,
    *mut *mut c_void,
    *mut *mut c_char,
) -> MpStatus;
type QiCutImageSegmenterSegmentImage = unsafe extern "C" fn(
    *mut c_void,
    MpImagePtr,
    *const sys::MpImageProcessingOptions,
    *mut sys::MpImageSegmenterResult,
    *mut *mut c_char,
) -> MpStatus;
type QiCutImageSegmenterCloseResult = unsafe extern "C" fn(*mut sys::MpImageSegmenterResult);
type QiCutImageSegmenterClose = unsafe extern "C" fn(*mut c_void, *mut *mut c_char) -> MpStatus;
type QiCutImageSegmenterGetLabels =
    unsafe extern "C" fn(*mut c_void, *mut sys::MpStringList, *mut *mut c_char) -> MpStatus;

#[repr(C)]
struct QiCutImageSegmenterOptionsV35 {
    base_options: MpBaseOptionsV35,
    running_mode: MpRunningMode,
    display_names_locale: *const c_char,
    output_confidence_masks: bool,
    output_category_mask: bool,
    result_callback:
        Option<unsafe extern "C" fn(MpStatus, *const sys::MpImageSegmenterResult, MpImagePtr, i64)>,
}

const _: () = assert!(size_of::<MpBaseOptionsV35>() == 56);
const _: () = assert!(size_of::<QiCutImageSegmenterOptionsV35>() == 88);
const _: () = assert!(offset_of!(QiCutImageSegmenterOptionsV35, running_mode) == 56);
const _: () = assert!(offset_of!(QiCutImageSegmenterOptionsV35, result_callback) == 80);
const _: () = assert!(size_of::<sys::MpImageSegmenterResult>() == 48);

struct QiCutImageSegmenterApi {
    image_create: QiCutImageCreateFromUint8Data,
    image_free: QiCutImageFree,
    image_width: QiCutImageGetWidth,
    image_height: QiCutImageGetHeight,
    image_channels: QiCutImageGetChannels,
    image_format: QiCutImageGetFormat,
    image_is_contiguous: QiCutImageIsContiguous,
    image_data_f32: QiCutImageDataFloat32,
    error_free: QiCutErrorFree,
    string_list_free: QiCutStringListFree,
    segmenter_create: QiCutImageSegmenterCreate,
    segmenter_segment: QiCutImageSegmenterSegmentImage,
    segmenter_close_result: QiCutImageSegmenterCloseResult,
    segmenter_close: QiCutImageSegmenterClose,
    segmenter_get_labels: QiCutImageSegmenterGetLabels,
}

pub(super) struct QiCutImageSegmenter {
    // Keep the C API DLL loaded until after the segmenter handle is closed.
    _library: Library,
    _model_path: CString,
    segmenter: *mut c_void,
    api: QiCutImageSegmenterApi,
    labels: Vec<String>,
}

impl QiCutImageSegmenter {
    pub(super) fn new(model_path: &Path) -> Result<Self, String> {
        let mediapipe = mediapipe::loader::lib()
            .map_err(|error| format!("could not load the pinned MediaPipe runtime: {error}"))?;
        if mediapipe.abi != sys::Abi::V0_10_35 {
            return Err(format!(
                "QiCut Image Segmenter requires the MediaPipe {} ABI; the loaded runtime is {:?}",
                mediapipe::MEDIAPIPE_VERSION,
                mediapipe.abi
            ));
        }
        if matches!(mediapipe.source, mediapipe::LibrarySource::Env(_)) {
            return Err(
                "QiCut Image Segmenter requires the pinned MediaPipe runtime, not MEDIAPIPE_LIB"
                    .to_owned(),
            );
        }

        // SAFETY: `loader::lib()` has already loaded and validated this pinned
        // official library. Opening the same path gives this wrapper its own
        // handle so the ImageSegmenter symbols remain valid for its lifetime.
        let library = unsafe { Library::new(mediapipe.source.path()) }
            .map_err(|error| format!("could not open the pinned MediaPipe C API: {error}"))?;
        let api = QiCutImageSegmenterApi::load(&library)?;
        let model_path = CString::new(model_path.to_string_lossy().as_bytes())
            .map_err(|_| "the segmentation model path contains an interior NUL byte".to_owned())?;
        let mut options = QiCutImageSegmenterOptionsV35 {
            base_options: MpBaseOptionsV35::new(
                ptr::null(),
                0,
                model_path.as_ptr(),
                sys::MpDelegate::MP_DELEGATE_CPU,
            ),
            running_mode: MpRunningMode::MP_RUNNING_MODE_IMAGE,
            display_names_locale: ptr::null(),
            output_confidence_masks: true,
            output_category_mask: false,
            result_callback: None,
        };
        let mut segmenter = ptr::null_mut();
        let mut error_message = ptr::null_mut();
        // SAFETY: options match the pinned v0.10.35 C header layout. The model
        // path and options remain alive through creation; the returned handle
        // is closed in Drop before `library` is unloaded.
        let status =
            unsafe { (api.segmenter_create)(&mut options, &mut segmenter, &mut error_message) };
        if status != MpStatus::kMpOk || segmenter.is_null() {
            let detail = qicut_take_error(&api, error_message);
            return Err(format!(
                "MediaPipe ImageSegmenter creation failed ({status:?}): {detail}"
            ));
        }

        let mut task = Self {
            _library: library,
            _model_path: model_path,
            segmenter,
            api,
            labels: Vec::new(),
        };
        task.labels = task.qicut_load_labels()?;
        Ok(task)
    }

    pub(super) fn segment(
        &mut self,
        width: u32,
        height: u32,
        rgb: &[u8],
    ) -> Result<super::QiCutImageSegmenterMask, String> {
        let expected_bytes = usize::try_from(u64::from(width) * u64::from(height) * 3)
            .map_err(|error| format!("RGB frame size is not representable: {error}"))?;
        if width == 0 || height == 0 || rgb.len() != expected_bytes {
            return Err("RGB frame dimensions do not match the supplied pixel data".to_owned());
        }
        let c_width = c_int::try_from(width).map_err(|_| "RGB frame width exceeds C API limits")?;
        let c_height =
            c_int::try_from(height).map_err(|_| "RGB frame height exceeds C API limits")?;
        let c_bytes = c_int::try_from(rgb.len()).map_err(|_| "RGB frame exceeds C API limits")?;

        let mut image = ptr::null_mut();
        let mut error_message = ptr::null_mut();
        // SAFETY: `rgb` is a live, correctly sized RGB8 buffer. The C API copies
        // pixel data before returning and produces an image freed below.
        let status = unsafe {
            (self.api.image_create)(
                MpImageFormat::kMpImageFormatSrgb,
                c_width,
                c_height,
                rgb.as_ptr(),
                c_bytes,
                &mut image,
                &mut error_message,
            )
        };
        if status != MpStatus::kMpOk || image.is_null() {
            let detail = qicut_take_error(&self.api, error_message);
            return Err(format!(
                "MediaPipe image creation failed ({status:?}): {detail}"
            ));
        }
        let image = QiCutImageGuard {
            image,
            free: self.api.image_free,
        };

        // SAFETY: Every field is a pointer or integer and zero is a valid
        // initial C result state; MediaPipe fills it on success.
        let mut result: sys::MpImageSegmenterResult = unsafe { zeroed() };
        let mut error_message = ptr::null_mut();
        // SAFETY: The task and image are live, result points to writable storage,
        // and null processing options select the C API defaults.
        let status = unsafe {
            (self.api.segmenter_segment)(
                self.segmenter,
                image.image,
                ptr::null(),
                &mut result,
                &mut error_message,
            )
        };
        if status != MpStatus::kMpOk {
            let detail = qicut_take_error(&self.api, error_message);
            return Err(format!(
                "MediaPipe image segmentation failed ({status:?}): {detail}"
            ));
        }
        let result = QiCutImageSegmenterResultGuard {
            result,
            close: self.api.segmenter_close_result,
        };

        let count = usize::try_from(result.result.confidence_masks_count)
            .map_err(|error| format!("confidence mask count is invalid: {error}"))?;
        if count == 0 || result.result.confidence_masks.is_null() {
            return Err("MediaPipe returned no confidence mask".to_owned());
        }
        let selected = self
            .labels
            .iter()
            .position(|label| {
                let label = label.to_ascii_lowercase();
                label.contains("person") || label.contains("foreground")
            })
            .unwrap_or(0);
        if selected >= count {
            return Err(format!(
                "MediaPipe label index {selected} has no corresponding confidence mask"
            ));
        }
        // SAFETY: The result reports `count` initialized pointers and `selected`
        // was checked to be in bounds.
        let mask_image = unsafe { *result.result.confidence_masks.add(selected) };
        if mask_image.is_null() {
            return Err("MediaPipe returned a null confidence mask image".to_owned());
        }

        // SAFETY: The selected mask belongs to the live result guard and remains
        // valid until its `CloseResult` runs below.
        let mask_width = unsafe { (self.api.image_width)(mask_image) };
        // SAFETY: Same live mask handle as above.
        let mask_height = unsafe { (self.api.image_height)(mask_image) };
        // SAFETY: Same live mask handle as above.
        let channels = unsafe { (self.api.image_channels)(mask_image) };
        // SAFETY: Same live mask handle as above.
        let format = unsafe { (self.api.image_format)(mask_image) };
        if mask_width <= 0
            || mask_height <= 0
            || channels != 1
            || format != MpImageFormat::kMpImageFormatVec32F1
        {
            return Err(
                "MediaPipe returned a confidence mask with an unsupported layout".to_owned(),
            );
        }
        let mask_width = u32::try_from(mask_width).map_err(|error| error.to_string())?;
        let mask_height = u32::try_from(mask_height).map_err(|error| error.to_string())?;
        let elements = usize::try_from(u64::from(mask_width) * u64::from(mask_height))
            .map_err(|error| format!("confidence mask size is not representable: {error}"))?;
        let mut data = ptr::null();
        let mut error_message = ptr::null_mut();
        // SAFETY: `mask_image` is live and `data` is writable storage for the
        // returned C-owned pointer. The pointer remains valid until result close.
        let status =
            unsafe { (self.api.image_data_f32)(mask_image, &mut data, &mut error_message) };
        if status != MpStatus::kMpOk || data.is_null() {
            let detail = qicut_take_error(&self.api, error_message);
            return Err(format!("MediaPipe mask read failed ({status:?}): {detail}"));
        }
        // SAFETY: DataFloat32 returns contiguous storage for VEC32F1 images. The
        // returned pointer is valid for `elements` values while the result lives.
        let values = unsafe { slice::from_raw_parts(data, elements) };
        // SAFETY: MpImageDataFloat32 makes non-contiguous image storage
        // contiguous before exposing its data pointer.
        if !unsafe { (self.api.image_is_contiguous)(mask_image) } {
            return Err("MediaPipe confidence mask data is not contiguous".to_owned());
        }
        if values.iter().any(|value| !value.is_finite()) {
            return Err("MediaPipe returned a non-finite confidence value".to_owned());
        }
        let invert = count == 1
            && self
                .labels
                .first()
                .is_some_and(|label| label.to_ascii_lowercase().contains("background"));
        let confidence = values
            .iter()
            .map(|value| {
                if invert {
                    1.0 - value.clamp(0.0, 1.0)
                } else {
                    value.clamp(0.0, 1.0)
                }
            })
            .collect();

        Ok(super::QiCutImageSegmenterMask {
            width: mask_width,
            height: mask_height,
            confidence,
        })
    }

    fn qicut_load_labels(&self) -> Result<Vec<String>, String> {
        // SAFETY: `MpStringList` contains only a pointer and an integer, and
        // all-zero values are the C API's empty output state.
        let mut labels: sys::MpStringList = unsafe { zeroed() };
        let mut error_message = ptr::null_mut();
        // SAFETY: `segmenter` is a live task handle and `labels` is writable C
        // result storage. The matching list-free function runs before return.
        let status = unsafe {
            (self.api.segmenter_get_labels)(self.segmenter, &mut labels, &mut error_message)
        };
        if status != MpStatus::kMpOk {
            let detail = qicut_take_error(&self.api, error_message);
            return Err(format!(
                "MediaPipe label lookup failed ({status:?}): {detail}"
            ));
        }
        let labels_guard = QiCutStringListGuard {
            labels,
            free: self.api.string_list_free,
        };
        let count = usize::try_from(labels_guard.labels.num_strings)
            .map_err(|error| format!("MediaPipe label count is invalid: {error}"))?;
        if count > 256 || (count > 0 && labels_guard.labels.strings.is_null()) {
            return Err("MediaPipe returned an invalid label list".to_owned());
        }
        let mut output = Vec::with_capacity(count);
        for index in 0..count {
            // SAFETY: `index` is bounded by the native count and the returned
            // string-list owns each valid NUL-terminated label until guard drop.
            let label = unsafe { *labels_guard.labels.strings.add(index) };
            if label.is_null() {
                return Err("MediaPipe returned a null category label".to_owned());
            }
            // SAFETY: The C API promises each label is NUL-terminated and owned
            // by the live string-list guard.
            output.push(
                unsafe { CStr::from_ptr(label) }
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        Ok(output)
    }
}

impl Drop for QiCutImageSegmenter {
    fn drop(&mut self) {
        if self.segmenter.is_null() {
            return;
        }
        let mut error_message = ptr::null_mut();
        // SAFETY: This task handle was created by the matching C API and is
        // closed once before the library field is dropped.
        let _ = unsafe { (self.api.segmenter_close)(self.segmenter, &mut error_message) };
        let _ = qicut_take_error(&self.api, error_message);
        self.segmenter = ptr::null_mut();
    }
}

impl QiCutImageSegmenterApi {
    fn load(library: &Library) -> Result<Self, String> {
        // SAFETY: The pinned library handle remains owned by the caller after
        // these function pointers are copied into the API table.
        unsafe {
            Ok(Self {
                image_create: qicut_symbol(library, b"MpImageCreateFromUint8Data\0")?,
                image_free: qicut_symbol(library, b"MpImageFree\0")?,
                image_width: qicut_symbol(library, b"MpImageGetWidth\0")?,
                image_height: qicut_symbol(library, b"MpImageGetHeight\0")?,
                image_channels: qicut_symbol(library, b"MpImageGetChannels\0")?,
                image_format: qicut_symbol(library, b"MpImageGetFormat\0")?,
                image_is_contiguous: qicut_symbol(library, b"MpImageIsContiguous\0")?,
                image_data_f32: qicut_symbol(library, b"MpImageDataFloat32\0")?,
                error_free: qicut_symbol(library, b"MpErrorFree\0")?,
                string_list_free: qicut_symbol(library, b"MpStringListFree\0")?,
                segmenter_create: qicut_symbol(library, b"MpImageSegmenterCreate\0")?,
                segmenter_segment: qicut_symbol(library, b"MpImageSegmenterSegmentImage\0")?,
                segmenter_close_result: qicut_symbol(library, b"MpImageSegmenterCloseResult\0")?,
                segmenter_close: qicut_symbol(library, b"MpImageSegmenterClose\0")?,
                segmenter_get_labels: qicut_symbol(library, b"MpImageSegmenterGetLabels\0")?,
            })
        }
    }
}

struct QiCutImageGuard {
    image: MpImagePtr,
    free: QiCutImageFree,
}

impl Drop for QiCutImageGuard {
    fn drop(&mut self) {
        // SAFETY: The image is a valid C API handle and this guard owns its
        // single matching free operation.
        unsafe { (self.free)(self.image) };
    }
}

struct QiCutImageSegmenterResultGuard {
    result: sys::MpImageSegmenterResult,
    close: QiCutImageSegmenterCloseResult,
}

impl Drop for QiCutImageSegmenterResultGuard {
    fn drop(&mut self) {
        // SAFETY: The result was initialized by a successful segmentation call
        // and the guard owns the single matching close operation.
        unsafe { (self.close)(&mut self.result) };
    }
}

struct QiCutStringListGuard {
    labels: sys::MpStringList,
    free: QiCutStringListFree,
}

impl Drop for QiCutStringListGuard {
    fn drop(&mut self) {
        // SAFETY: The list was initialized by a successful label lookup and
        // the guard owns the matching C API deallocation.
        unsafe { (self.free)(&mut self.labels) };
    }
}

fn qicut_take_error(api: &QiCutImageSegmenterApi, message: *mut c_char) -> String {
    if message.is_null() {
        return "the native API did not provide additional details".to_owned();
    }
    // SAFETY: MediaPipe returns a NUL-terminated message allocated by its C API.
    let text = unsafe { CStr::from_ptr(message) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: The matching MpErrorFree function owns this allocation.
    unsafe { (api.error_free)(message) };
    text
}

unsafe fn qicut_symbol<T: Copy>(library: &Library, name: &'static [u8]) -> Result<T, String> {
    // SAFETY: The requested symbol names and ABI types match MediaPipe's
    // v0.10.35 C headers; the library remains alive in the owning segmenter.
    let symbol = unsafe { library.get::<T>(name) }
        .map_err(|error| format!("MediaPipe C API symbol {:?} is unavailable: {error}", name))?;
    Ok(*symbol)
}

// Adapted from Serein (https://github.com/ViceVerse-cz/Serein) at commit a0e72cc,
// file `crates/discord-voice/src/video_encode_windows.rs`.
// Copyright (c) 2026 Serein contributors. Licensed under MIT OR Apache-2.0; Chudcord's
// modifications are under the same terms. See crates/voice/NOTICE.md.
//
// Chudcord changes: screen sharing only (the camera's Baseline profile and I420 entry
// point removed); `Config` is `screen.rs`'s `HardwareConfig`; the keyframe interval comes
// from the caller; a half-second rate-control buffer bounds keyframe size; a picture over
// the transport limit is reported as `OVERSIZED` (dropped) instead of a failed encoder.
//! Bounded Media Foundation hardware H.264 encoder for Windows screen sharing.
// Media Foundation is a COM API: every call below goes through the `windows` crate's
// unsafe bindings. Each block states the invariant it relies on.
#![allow(unsafe_code)]

use super::HardwareConfig as Config;
use crate::stats::Engine;
use std::{
    marker::PhantomData,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        System::Variant::VARIANT,
    },
    core::Interface,
};

pub(crate) const ENGINE: Engine = Engine::MediaFoundationHardware;

const UNAVAILABLE: &str = "Windows hardware video encoding is unavailable";
const FAILED: &str = "Windows hardware video encoding failed";
const STALLED: &str = "Windows hardware video encoding took too long";
/// One encoded picture exceeded `Config::max_bytes`; the encoder itself is fine.
pub(crate) const OVERSIZED: &str = "Encoded screen frame exceeds the sharing limit";

/// How long an encoder that is let go may take to finish the pictures inside it.
const PATIENCE: Duration = Duration::from_secs(1);
/// Nothing heard from it for this long after the last of them: its threads are done.
const QUIET: Duration = Duration::from_millis(50);

struct Runtime(PhantomData<Rc<()>>);

impl Runtime {
    fn open() -> Result<Self, &'static str> {
        // SAFETY: The screen encoder owns this worker thread and balances both calls in Drop.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(|_| UNAVAILABLE)?;
            if MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).is_err() {
                CoUninitialize();
                return Err(UNAVAILABLE);
            }
        }
        Ok(Self(PhantomData))
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: Balanced with Runtime::open on the same worker thread.
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub(crate) struct Encoder {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    codec: ICodecAPI,
    // (Always there, except for an encoder that is left as it is: see `drop`.)
    activate: Option<Activated>,
    runtime: Option<Runtime>,
    frame: i64,
    duration: i64,
    need_input: usize,
    have_output: usize,
    /// Pictures it was given and hasn't told of since.
    inside: usize,
    /// When it last told of anything.
    heard: Instant,
    provides_samples: bool,
    max_bytes: usize,
    max_buffer_bytes: usize,
}

struct Activated(IMFActivate);

impl Drop for Activated {
    fn drop(&mut self) {
        // SAFETY: The activation and its object stay on the Media Foundation worker.
        unsafe {
            let _ = self.0.ShutdownObject();
        }
    }
}

impl Encoder {
    pub(crate) fn new(config: Config) -> Result<Self, &'static str> {
        let runtime = Runtime::open()?;
        // SAFETY: Media Foundation owns returned COM objects; the activation array is cleared
        // before its CoTaskMem allocation is released.
        unsafe {
            let activate = Activated(hardware_encoder()?);
            let transform: IMFTransform = activate.0.ActivateObject().map_err(|_| UNAVAILABLE)?;
            let attributes = transform.GetAttributes().map_err(|_| UNAVAILABLE)?;
            if attributes.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) == 0 {
                return Err(UNAVAILABLE);
            }
            attributes
                .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
                .map_err(|_| UNAVAILABLE)?;
            let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            let codec: ICodecAPI = transform.cast().map_err(|_| UNAVAILABLE)?;
            let _ = codec.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
            let _ = codec.SetValue(
                &CODECAPI_AVEncCommonRateControlMode,
                &VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32),
            );
            let _ = codec.SetValue(
                &CODECAPI_AVEncCommonMeanBitRate,
                &VARIANT::from(config.bit_rate),
            );
            // Half a second of rate-control buffer (in bits): low latency, and a keyframe
            // stays well under the transport's frame limit even at 20 Mbit/s.
            let _ = codec.SetValue(
                &CODECAPI_AVEncCommonBufferSize,
                &VARIANT::from(config.bit_rate / 2),
            );
            let _ = codec.SetValue(
                &CODECAPI_AVEncMPVDefaultBPictureCount,
                &VARIANT::from(0_u32),
            );
            let _ = codec.SetValue(
                &CODECAPI_AVEncMPVGOPSize,
                &VARIANT::from(config.keyframe_interval.max(1)),
            );

            let output = video_type(config, MFVideoFormat_H264)?;
            output
                .SetUINT32(&MF_MT_AVG_BITRATE, config.bit_rate)
                .map_err(|_| UNAVAILABLE)?;
            // Advisory: an encoder that rejects the attribute keeps its own default profile.
            let _ = output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32);
            transform
                .SetOutputType(0, &output, 0)
                .map_err(|_| UNAVAILABLE)?;

            let input = video_type(config, MFVideoFormat_NV12)?;
            input
                .SetUINT32(&MF_MT_DEFAULT_STRIDE, config.width)
                .map_err(|_| UNAVAILABLE)?;
            transform
                .SetInputType(0, &input, 0)
                .map_err(|_| UNAVAILABLE)?;

            let info = transform.GetOutputStreamInfo(0).map_err(|_| UNAVAILABLE)?;
            // cbSize is minimum output-buffer capacity, not the encoded sample length.
            // Permit a bounded raw-picture-sized allocation while keeping the transport's
            // compressed frame cap enforced by sample_bytes after ProcessOutput.
            let max_buffer_bytes = (config.width as usize)
                .checked_mul(config.height as usize)
                .and_then(|pixels| pixels.checked_mul(4))
                .filter(|bytes| *bytes <= crate::screen::MAX_RAW_BYTES)
                .ok_or(UNAVAILABLE)?
                .max(config.max_bytes);
            let provides_samples = info.dwFlags
                & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                    | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32)
                != 0;
            if !provides_samples {
                output_buffer_size(&info, max_buffer_bytes)?;
            }
            let events = transform.cast().map_err(|_| UNAVAILABLE)?;
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .map_err(|_| UNAVAILABLE)?;
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                .map_err(|_| UNAVAILABLE)?;
            Ok(Self {
                transform,
                events,
                codec,
                activate: Some(activate),
                runtime: Some(runtime),
                frame: 0,
                duration: 10_000_000 / i64::from(config.fps),
                max_bytes: config.max_bytes,
                max_buffer_bytes,
                need_input: 0,
                have_output: 0,
                inside: 0,
                heard: Instant::now(),
                provides_samples,
            })
        }
    }

    pub(crate) fn set_bitrate(&mut self, bitrate: u32) -> Result<(), &'static str> {
        // SAFETY: Dynamic codec control stays on the encoder's owning worker.
        unsafe {
            self.codec
                .SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate))
                .map_err(|_| FAILED)
        }
    }

    /// Encode one `length`-byte NV12 picture that `fill` writes into the native buffer.
    pub(crate) fn encode_with(
        &mut self,
        length: usize,
        force_keyframe: bool,
        fill: impl FnOnce(&mut [u8]) -> Result<(), &'static str>,
    ) -> Result<(Vec<u8>, bool), &'static str> {
        self.give(length, force_keyframe, fill)?;
        self.wait_for_output()?;
        self.take_output()
    }

    /// Give the encoder a picture, which it then works on by itself.
    fn give(
        &mut self,
        length: usize,
        force_keyframe: bool,
        fill: impl FnOnce(&mut [u8]) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        self.wait_for_input()?;
        if force_keyframe {
            // SAFETY: Codec control is called on the owning worker before this input sample.
            unsafe {
                self.codec
                    // Microsoft specifies ULONG (VT_UI4), not VARIANT_BOOL. A rejected
                    // command otherwise silently sends camera and screen share to software.
                    .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &force_keyframe_value())
                    .map_err(|_| FAILED)?;
            }
        }
        // SAFETY: The allocation is exactly the validated NV12 size; Lock is balanced by Unlock.
        unsafe {
            let native_length = u32::try_from(length).map_err(|_| FAILED)?;
            let buffer = MFCreateMemoryBuffer(native_length).map_err(|_| FAILED)?;
            let mut data = std::ptr::null_mut();
            let mut capacity = 0;
            buffer
                .Lock(&mut data, Some(&mut capacity), None)
                .map_err(|_| FAILED)?;
            if data.is_null() || capacity < native_length {
                let _ = buffer.Unlock();
                return Err(FAILED);
            }
            let destination = std::slice::from_raw_parts_mut(data, length);
            if fill(destination).is_err() {
                let _ = buffer.Unlock();
                return Err(FAILED);
            }
            buffer.Unlock().map_err(|_| FAILED)?;
            buffer.SetCurrentLength(native_length).map_err(|_| FAILED)?;
            let sample = MFCreateSample().map_err(|_| FAILED)?;
            sample.AddBuffer(&buffer).map_err(|_| FAILED)?;
            sample
                .SetSampleTime(self.frame * self.duration)
                .map_err(|_| FAILED)?;
            sample
                .SetSampleDuration(self.duration)
                .map_err(|_| FAILED)?;
            self.frame += 1;
            self.transform
                .ProcessInput(0, &sample, 0)
                .map_err(|_| FAILED)?;
        }
        self.inside += 1;
        Ok(())
    }

    fn wait_for_input(&mut self) -> Result<(), &'static str> {
        self.wait_until(|encoder| encoder.need_input != 0)?;
        self.need_input -= 1;
        Ok(())
    }

    fn wait_for_output(&mut self) -> Result<(), &'static str> {
        self.wait_until(|encoder| encoder.have_output != 0)?;
        self.have_output -= 1;
        Ok(())
    }

    fn wait_until(&mut self, ready: impl Fn(&Self) -> bool) -> Result<(), &'static str> {
        self.wait_at_most(Duration::from_millis(250), ready)
    }

    fn wait_at_most(&mut self, time: Duration, ready: impl Fn(&Self) -> bool) -> Result<(), &'static str> {
        let deadline = Instant::now() + time;
        while !ready(self) {
            // SAFETY: Event polling stays on the worker that owns this MFT.
            let event = unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) };
            match event {
                Ok(event) => unsafe {
                    self.heard = Instant::now();
                    if event.GetStatus().map_err(|_| FAILED)?.is_err() {
                        return Err(FAILED);
                    }
                    match event.GetType().map_err(|_| FAILED)? as i32 {
                        kind if kind == METransformNeedInput.0 => self.need_input += 1,
                        kind if kind == METransformHaveOutput.0 => {
                            self.have_output += 1;
                            self.inside = self.inside.saturating_sub(1);
                        }
                        kind if kind == MEError.0 => return Err(FAILED),
                        _ => {}
                    }
                },
                Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => {
                    if Instant::now() >= deadline {
                        return Err(STALLED);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(_) => return Err(FAILED),
            }
        }
        Ok(())
    }

    fn take_output(&self) -> Result<(Vec<u8>, bool), &'static str> {
        // SAFETY: The output struct is fully initialized. Chudcord takes ownership of either the
        // transform-provided sample or Chudcord's cloned sample before releasing its native fields.
        unsafe {
            let own = if self.provides_samples {
                None
            } else {
                let info = self.transform.GetOutputStreamInfo(0).map_err(|_| FAILED)?;
                let size = output_buffer_size(&info, self.max_buffer_bytes)?;
                let buffer = MFCreateMemoryBuffer(size).map_err(|_| FAILED)?;
                let sample = MFCreateSample().map_err(|_| FAILED)?;
                sample.AddBuffer(&buffer).map_err(|_| FAILED)?;
                Some(sample)
            };
            let mut output = MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: std::mem::ManuallyDrop::new(own.clone()),
                dwStatus: 0,
                pEvents: std::mem::ManuallyDrop::new(None),
            };
            let mut status = 0;
            let result =
                self.transform
                    .ProcessOutput(0, std::slice::from_mut(&mut output), &mut status);
            let sample = std::mem::ManuallyDrop::into_inner(output.pSample).or(own);
            drop(std::mem::ManuallyDrop::into_inner(output.pEvents));
            result.map_err(|_| FAILED)?;
            let sample = sample.ok_or(FAILED)?;
            let data = sample_bytes(&sample, self.max_bytes)?;
            crate::video::validate_source(&data).map_err(|_| FAILED)?;
            let keyframe = crate::video_codec::is_keyframe(&data);
            Ok((data, keyframe))
        }
    }
}

fn force_keyframe_value() -> VARIANT {
    VARIANT::from(1_u32)
}

fn output_buffer_size(info: &MFT_OUTPUT_STREAM_INFO, limit: usize) -> Result<u32, &'static str> {
    if info.cbSize == 0 || info.cbSize as usize > limit {
        return Err(FAILED);
    }
    Ok(info.cbSize)
}

impl Encoder {
    /// Take out the pictures still inside, until the driver's threads have nothing left to do.
    /// Whether they have.
    fn finish(&mut self) -> bool {
        let deadline = Instant::now() + PATIENCE;
        loop {
            // (Some go on with the next picture only once the one before is taken.)
            while self.have_output != 0 {
                self.have_output -= 1;
                let _ = self.take_output();
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let idle = |encoder: &Self| encoder.inside == 0 && encoder.heard.elapsed() >= QUIET;
            match self.wait_at_most(left, |encoder| encoder.have_output != 0 || idle(encoder)) {
                Ok(()) if self.have_output == 0 => return true,
                Ok(()) => {}
                Err(_) => return false,
            }
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // The driver works on a picture with threads of its own. NVIDIA's encoder that is shut
        // down before they are done crashes in them, and Chudcord with it: they come first, and
        // one that is stuck stays as it is, with what it holds, until Chudcord ends.
        if !self.finish() {
            log::warn!("the graphics card's video encoder is stuck: left as it is");
            std::mem::forget((self.transform.clone(), self.activate.take(), self.runtime.take()));
            return;
        }
        // SAFETY: Nothing is inside any more; the encoder's owning worker shuts it down.
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        }
        // (Then its fields go in their order: the encoder, its activation, and Media
        // Foundation last.)
    }
}

unsafe fn hardware_encoder() -> Result<IMFActivate, &'static str> {
    unsafe {
        let input = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_NV12,
        };
        let output = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_H264,
        };
        let mut entries = std::ptr::null_mut();
        let mut count = 0;
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut entries,
            &mut count,
        )
        .map_err(|_| UNAVAILABLE)?;
        if entries.is_null() {
            return Err(UNAVAILABLE);
        }
        if count == 0 {
            CoTaskMemFree(Some(entries.cast()));
            return Err(UNAVAILABLE);
        }
        let entries_slice = std::slice::from_raw_parts_mut(entries, count as usize);
        let selected = entries_slice.first_mut().and_then(Option::take);
        for entry in entries_slice {
            *entry = None;
        }
        CoTaskMemFree(Some(entries.cast()));
        selected.ok_or(UNAVAILABLE)
    }
}

unsafe fn video_type(
    config: Config,
    subtype: windows::core::GUID,
) -> Result<IMFMediaType, &'static str> {
    unsafe {
        let media_type = MFCreateMediaType().map_err(|_| UNAVAILABLE)?;
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|_| UNAVAILABLE)?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, &subtype)
            .map_err(|_| UNAVAILABLE)?;
        media_type
            .SetUINT64(
                &MF_MT_FRAME_SIZE,
                (u64::from(config.width) << 32) | u64::from(config.height),
            )
            .map_err(|_| UNAVAILABLE)?;
        media_type
            .SetUINT64(&MF_MT_FRAME_RATE, u64::from(config.fps) << 32 | 1)
            .map_err(|_| UNAVAILABLE)?;
        media_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1_u64 << 32 | 1)
            .map_err(|_| UNAVAILABLE)?;
        media_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|_| UNAVAILABLE)?;
        Ok(media_type)
    }
}

fn sample_bytes(sample: &IMFSample, max_bytes: usize) -> Result<Vec<u8>, &'static str> {
    // SAFETY: Length is bounded before allocation; Lock's pointer is borrowed until Unlock.
    unsafe {
        if sample.GetTotalLength().map_err(|_| FAILED)? as usize > max_bytes {
            return Err(OVERSIZED);
        }
        let buffer = sample.ConvertToContiguousBuffer().map_err(|_| FAILED)?;
        let mut data = std::ptr::null_mut();
        let mut capacity = 0;
        let mut length = 0;
        buffer
            .Lock(&mut data, Some(&mut capacity), Some(&mut length))
            .map_err(|_| FAILED)?;
        let result = if data.is_null() || length > capacity || length as usize > max_bytes {
            Err(FAILED)
        } else {
            Ok(std::slice::from_raw_parts(data, length as usize).to_vec())
        };
        buffer.Unlock().map_err(|_| FAILED)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An encoder that failed is let go with a picture still inside it, which the graphics
    /// driver's own threads are working on. Several at once are slow enough for that: without
    /// `finish`, this crashed every time on an NVIDIA card. (Nothing to test where no graphics
    /// card encodes H.264.)
    #[test]
    fn encoders_let_go_at_work_harm_nothing() {
        let (width, height) = (3840_u32, 2160_u32);
        let config = Config { width, height, fps: 60, bit_rate: 20_000_000, max_bytes: 4 << 20, keyframe_interval: 60 };
        let length = (width * height) as usize * 3 / 2;
        // (`ROUNDS=100` for a long run.)
        let rounds: usize = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(2);
        let several: Vec<_> = (0..6_usize)
            .map(|worker| {
                std::thread::spawn(move || {
                    let picture: Vec<u8> = (0..length).map(|i| (i as u32).wrapping_mul(2_654_435_761).rotate_left(worker as u32) as u8).collect();
                    let fill = |to: &mut [u8]| {
                        to.copy_from_slice(&picture);
                        Ok(())
                    };
                    let (mut let_go, mut finished) = (0, 0);
                    for round in 0..rounds {
                        let Ok(mut encoder) = Encoder::new(config) else { continue };
                        for _ in 0..(round + worker) % 3 {
                            let _ = encoder.encode_with(length, false, fill);
                        }
                        if encoder.give(length, round % 2 == 0, fill).is_err() {
                            continue;
                        }
                        std::thread::sleep(Duration::from_millis((round * 7 % 30) as u64));
                        let_go += 1;
                        // One that never finishes is left as it is.
                        if worker == 0 && round == 0 {
                            encoder.inside += 1;
                            assert!(!encoder.finish());
                        } else if round % 2 == 0 {
                            finished += usize::from(encoder.finish());
                        }
                        drop(encoder);
                    }
                    (let_go, finished)
                })
            })
            .collect();
        let done: Vec<_> = several.into_iter().map(|t| t.join().unwrap()).collect();
        // (What still ran then has ended.)
        std::thread::sleep(Duration::from_secs(1));
        eprintln!("let go at work, and seen to finish: {done:?}");
    }

    #[test]
    fn larger_native_buffer_does_not_relax_encoded_sample_limit() {
        let _runtime = Runtime::open().unwrap();
        let limit = 64 * 1024;
        // Synthetic memory only: no transform, GPU, capture device or transport.
        unsafe {
            let capacity = 640 * 480 * 3 / 2;
            assert!(capacity > limit);
            let buffer = MFCreateMemoryBuffer(capacity as u32).unwrap();
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None).unwrap();
            std::ptr::write_bytes(data, 0x2a, capacity);
            buffer.Unlock().unwrap();
            buffer.SetCurrentLength(limit as u32).unwrap();
            let sample = MFCreateSample().unwrap();
            sample.AddBuffer(&buffer).unwrap();
            let encoded = sample_bytes(&sample, limit).unwrap();
            assert_eq!(encoded.len(), limit);
            assert!(encoded.iter().all(|&byte| byte == 0x2a));
            buffer.SetCurrentLength(limit as u32 + 1).unwrap();
            assert!(sample_bytes(&sample, limit).is_err());
        }

        {
            let mut info = MFT_OUTPUT_STREAM_INFO {
                dwFlags: 0,
                cbSize: 1280 * 720 * 3 / 2,
                cbAlignment: 0,
            };
            assert!(info.cbSize as usize > 64 * 1024);
            assert_eq!(
                output_buffer_size(&info, 1280 * 720 * 4).unwrap(),
                info.cbSize
            );
            assert!(output_buffer_size(&info, 1024).is_err());
            info.cbSize = 0;
            assert!(output_buffer_size(&info, 1280 * 720 * 4).is_err());
            info.cbSize = u32::MAX;
            assert!(output_buffer_size(&info, 1280 * 720 * 4).is_err());
        }

        {
            let value = force_keyframe_value();
            assert_eq!(value.vt(), windows::Win32::System::Variant::VT_UI4);
            assert_eq!(u32::try_from(&value).unwrap(), 1);
        }
    }
}

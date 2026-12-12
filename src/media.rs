//! libmpv's client and OpenGL render APIs. Players stay on eframe's GL thread.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_ulong, c_void},
    path::Path,
    ptr::{self, NonNull},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::{
    egui_glow::CallbackFn,
    glow::{self, HasContext as _},
};
use egui::{Context, PaintCallback, Painter, Rect, TextureFilter};
use libloading::os::windows::Library;

use crate::playback::Direction;

type Result<T> = std::result::Result<T, String>;
type Wakeup = Option<unsafe extern "C" fn(*mut c_void)>;
type ProcAddress = unsafe extern "system" fn(*const c_char) -> *mut c_void;

// These values and layouts are from libmpv's client.h, render.h and render_gl.h.
const COMMAND_REPLY: c_int = 5;
const END_FILE: c_int = 7;
const FILE_LOADED: c_int = 8;
const VIDEO_RECONFIG: c_int = 17;
const SEEK: c_int = 20;
const PLAYBACK_RESTART: c_int = 21;
const PROPERTY_CHANGE: c_int = 22;
const END_ERROR: c_int = 4;
const FORMAT_FLAG: c_int = 3;
const FORMAT_INT64: c_int = 4;
const FORMAT_DOUBLE: c_int = 5;
const RENDER_API_TYPE: c_int = 1;
const RENDER_OPENGL_INIT: c_int = 2;
const RENDER_OPENGL_FBO: c_int = 3;
const RENDER_FLIP_Y: c_int = 4;
const RENDER_BLOCK_FOR_TARGET_TIME: c_int = 12;
const RENDER_UPDATE_FRAME: u64 = 1;
const LOAD_REPLY: u64 = 1;
const POSITION_PROPERTY: u64 = 2;
const EOF_PROPERTY: u64 = 3;
const MOVE_REPLY: u64 = 4;
const PAUSE_PROPERTY: u64 = 5;

#[repr(C)]
struct MpvHandle {
    _opaque: [u8; 0],
}

#[repr(C)]
struct MpvRenderContext {
    _opaque: [u8; 0],
}

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *const c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct EventProperty {
    name: *const c_char,
    format: c_int,
    data: *const c_void,
}

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

impl RenderParam {
    fn value<T>(kind: c_int, data: &mut T) -> Self {
        Self {
            kind,
            data: ptr::from_mut(data).cast(),
        }
    }

    fn end() -> Self {
        Self {
            kind: 0,
            data: ptr::null_mut(),
        }
    }
}

#[repr(C)]
struct GlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct MpvFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

// libloading supplies the function pointers, so no extern block or link-time mpv import is needed.
struct Api {
    mpv_client_api_version: unsafe extern "C" fn() -> c_ulong,
    mpv_create: unsafe extern "C" fn() -> *mut MpvHandle,
    mpv_initialize: unsafe extern "C" fn(*mut MpvHandle) -> c_int,
    mpv_terminate_destroy: unsafe extern "C" fn(*mut MpvHandle),
    mpv_set_option_string:
        unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int,
    mpv_get_property:
        unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int,
    mpv_get_property_string: unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> *mut c_char,
    mpv_free: unsafe extern "C" fn(*mut c_void),
    mpv_observe_property: unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int,
    mpv_command_async: unsafe extern "C" fn(*mut MpvHandle, u64, *const *const c_char) -> c_int,
    mpv_wait_event: unsafe extern "C" fn(*mut MpvHandle, f64) -> *const MpvEvent,
    mpv_set_wakeup_callback: unsafe extern "C" fn(*mut MpvHandle, Wakeup, *mut c_void),
    mpv_error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    mpv_render_context_create:
        unsafe extern "C" fn(*mut *mut MpvRenderContext, *mut MpvHandle, *mut RenderParam) -> c_int,
    mpv_render_context_set_update_callback:
        unsafe extern "C" fn(*mut MpvRenderContext, Wakeup, *mut c_void),
    mpv_render_context_update: unsafe extern "C" fn(*mut MpvRenderContext) -> u64,
    mpv_render_context_render:
        unsafe extern "C" fn(*mut MpvRenderContext, *mut RenderParam) -> c_int,
    mpv_render_context_free: unsafe extern "C" fn(*mut MpvRenderContext),
    _library: Library,
}

impl Api {
    fn load() -> Result<Self> {
        let path = std::env::current_exe()
            .map_err(|err| err.to_string())?
            .with_file_name("libmpv-2.dll");
        if !path.is_file() {
            return Err("Place libmpv-2.dll beside framediff.exe to open media.".into());
        }
        // SAFETY: Load the app-local library by its absolute path. Search for its dependencies
        // in the library directory and System32, without using the current working directory.
        let library = unsafe { Library::load_with_flags(&path, 0x0000_0100 | 0x0000_0800) }
            .map_err(|err| format!("Could not load libmpv-2.dll: {err}"))?;
        macro_rules! load_symbols {
            ($($name:ident),+ $(,)?) => {
                Self {
                    // SAFETY: The named libmpv exports have the C signatures declared above.
                    $($name: unsafe { *library.get(concat!(stringify!($name), "\0").as_bytes())
                        .map_err(|err| format!("libmpv is missing {}: {err}", stringify!($name)))? },)+
                    _library: library,
                }
            };
        }
        let api = load_symbols!(
            mpv_client_api_version,
            mpv_create,
            mpv_initialize,
            mpv_terminate_destroy,
            mpv_set_option_string,
            mpv_get_property,
            mpv_get_property_string,
            mpv_free,
            mpv_observe_property,
            mpv_command_async,
            mpv_wait_event,
            mpv_set_wakeup_callback,
            mpv_error_string,
            mpv_render_context_create,
            mpv_render_context_set_update_callback,
            mpv_render_context_update,
            mpv_render_context_render,
            mpv_render_context_free,
        );
        // SAFETY: This export takes no arguments and the library is still loaded.
        let version = unsafe { (api.mpv_client_api_version)() };
        if version >> 16 != 2 {
            return Err(format!(
                "Unsupported libmpv client API {}.{}.",
                version >> 16,
                version & 0xffff
            ));
        }
        Ok(api)
    }

    fn error(&self, code: c_int) -> String {
        // SAFETY: libmpv returns a static, terminated string even for unknown error codes.
        unsafe { CStr::from_ptr((self.mpv_error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }

    fn check(&self, code: c_int) -> Result<()> {
        if code < 0 {
            Err(self.error(code))
        } else {
            Ok(())
        }
    }
}

struct GlLoader {
    library: Library,
    lookup: ProcAddress,
}

impl GlLoader {
    fn load() -> Result<Self> {
        // glutin prefers WGL and can fall back to an already loaded EGL provider.
        for (library, current, lookup) in [
            (
                "opengl32.dll",
                c"wglGetCurrentContext",
                c"wglGetProcAddress",
            ),
            ("libEGL.dll", c"eglGetCurrentContext", c"eglGetProcAddress"),
            (
                "atioglxx.dll",
                c"eglGetCurrentContext",
                c"eglGetProcAddress",
            ),
        ] {
            let Ok(library) = Library::open_already_loaded(library) else {
                continue;
            };
            // SAFETY: These are the documented WGL/EGL signatures. eframe's GL context is current.
            let loader = unsafe {
                let Ok(current) = library
                    .get::<unsafe extern "system" fn() -> *mut c_void>(current.to_bytes_with_nul())
                else {
                    continue;
                };
                if current().is_null() {
                    continue;
                }
                *library
                    .get::<ProcAddress>(lookup.to_bytes_with_nul())
                    .map_err(|err| err.to_string())?
            };
            return Ok(Self {
                library,
                lookup: loader,
            });
        }
        Err("Could not resolve the active Windows OpenGL context.".into())
    }
}

unsafe extern "C" fn gl_proc_address(data: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: mpv passes the retained GlLoader and a terminated GL symbol name on the GL thread.
    let (loader, name) = unsafe { (&*data.cast::<GlLoader>(), CStr::from_ptr(name)) };
    // SAFETY: The name and current GL context satisfy the platform resolver's contract.
    let address = unsafe { (loader.lookup)(name.as_ptr()) };
    if matches!(address as usize, 0..=3 | usize::MAX) {
        // WGL does not resolve OpenGL 1.1 functions. Those are exported by opengl32.dll.
        // SAFETY: The result is used only as a GL procedure address, by name, by libmpv.
        unsafe { loader.library.get::<*mut c_void>(name.to_bytes_with_nul()) }
            .map_or(ptr::null_mut(), |symbol| *symbol)
    } else {
        address
    }
}

unsafe extern "C" fn wakeup(data: *mut c_void) {
    // SAFETY: Player owns this Context until the callbacks have been unregistered and mpv is gone.
    unsafe { &*data.cast::<Context>() }.request_repaint();
}

pub struct Engine {
    api: Api,
    loader: GlLoader,
    gl: Arc<glow::Context>,
    max_extent: c_int,
}

impl Engine {
    pub fn load(gl: Arc<glow::Context>) -> Result<Rc<Self>> {
        let api = Api::load()?;
        let loader = GlLoader::load()?;
        // SAFETY: eframe has made the root GL context current for this update.
        let max_extent = unsafe { gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE) };
        Ok(Rc::new(Self {
            api,
            loader,
            gl,
            max_extent,
        }))
    }

    pub fn open(self: &Rc<Self>, path: &Path, visible: bool, ctx: &Context) -> Result<Player> {
        let path = path.to_str().ok_or("libmpv requires a UTF-8 file path.")?;
        let path = CString::new(path).map_err(|err| err.to_string())?;
        // SAFETY: libmpv is loaded and mpv_create does not take arguments.
        let handle = NonNull::new(unsafe { (self.api.mpv_create)() })
            .ok_or("Could not create a libmpv player.")?;
        let mut player = Player {
            engine: Rc::clone(self),
            handle,
            render: None,
            callback: Box::new(ctx.clone()),
            target: None,
            extent: None,
            dirty: false,
            metadata: None,
            ready: false,
            paused: true,
            pause_confirmed: true,
            muted: true,
            speed: 1.0,
            position: 0.0,
            eof: false,
            motion: None,
        };
        player.initialize(&path, visible)?;
        Ok(player)
    }
}

#[derive(Clone, PartialEq)]
pub struct Metadata {
    pub video: bool,
    pub audio: bool,
    pub duration: Option<f64>,
    pub resolution: Option<[c_int; 2]>,
    pub frame_rate: Option<f64>,
    pub codec: Option<String>,
    pub container: Option<String>,
}

impl Metadata {
    pub fn seek_position(&self, position: f64) -> f64 {
        if let Some(duration) = self.duration {
            // Stay on the last decodable frame when the shared playhead exceeds this clip.
            let frame = 1.0 / self.frame_rate.unwrap_or(25.0);
            position.min((duration - frame).max(0.0))
        } else {
            position
        }
    }
}

enum MotionKind {
    Seek { started: bool },
    Step { position: f64 },
}

struct Motion {
    kind: MotionKind,
    deadline: Instant,
}

pub struct Player {
    engine: Rc<Engine>,
    handle: NonNull<MpvHandle>,
    render: Option<NonNull<MpvRenderContext>>,
    callback: Box<Context>,
    target: Option<Target>,
    extent: Option<[c_int; 2]>,
    dirty: bool,
    metadata: Option<Metadata>,
    ready: bool,
    paused: bool,
    pause_confirmed: bool,
    muted: bool,
    speed: f64,
    position: f64,
    eof: bool,
    motion: Option<Motion>,
}

impl Player {
    fn initialize(&mut self, path: &CStr, visible: bool) -> Result<()> {
        let api = &self.engine.api;
        let handle = self.handle.as_ptr();
        for (name, value) in [
            (c"config", c"no"),
            (c"load-scripts", c"no"),
            (c"ytdl", c"no"),
            (c"vo", if visible { c"libmpv" } else { c"null" }),
            (c"hwdec", if visible { c"auto-safe" } else { c"no" }),
            (c"aid", if visible { c"auto" } else { c"no" }),
            (c"sid", c"no"),
            (c"audio-display", c"no"),
            (c"sub-auto", c"no"),
            (c"audio-file-auto", c"no"),
            (c"cache", c"no"),
            (c"demuxer-readahead-secs", c"0.25"),
            (c"osd-level", c"0"),
            (c"image-display-duration", c"inf"),
            (c"pause", c"yes"),
            (c"mute", c"yes"),
            (c"keep-open", c"yes"),
            (c"keep-open-pause", c"no"),
        ] {
            // SAFETY: The handle is live and the option strings are terminated.
            let status =
                unsafe { (api.mpv_set_option_string)(handle, name.as_ptr(), value.as_ptr()) };
            api.check(status)
                .map_err(|err| format!("libmpv option {}: {err}", name.to_string_lossy()))?;
        }
        // SAFETY: The handle is live, configured and has not yet been initialized.
        api.check(unsafe { (api.mpv_initialize)(handle) })?;

        if visible {
            self.create_renderer()?;
        }
        let api = &self.engine.api;
        let data = ptr::from_ref(self.callback.as_ref()).cast_mut().cast();
        // SAFETY: The callback borrows the boxed Context only while registered.
        unsafe { (api.mpv_set_wakeup_callback)(handle, Some(wakeup), data) };
        if visible {
            for (id, name, format) in [
                (POSITION_PROPERTY, c"time-pos", FORMAT_DOUBLE),
                (EOF_PROPERTY, c"eof-reached", FORMAT_FLAG),
                (PAUSE_PROPERTY, c"pause", FORMAT_FLAG),
            ] {
                // SAFETY: The handle is live and the name is a terminated property string.
                api.check(unsafe {
                    (api.mpv_observe_property)(handle, id, name.as_ptr(), format)
                })?;
            }
        }
        self.command(
            LOAD_REPLY,
            &[c"loadfile".as_ptr(), path.as_ptr(), ptr::null()],
        )
    }

    fn create_renderer(&mut self) -> Result<()> {
        let api = &self.engine.api;
        let mut init = GlInit {
            get_proc_address: gl_proc_address,
            get_proc_address_ctx: ptr::from_ref(&self.engine.loader).cast_mut().cast(),
        };
        let mut params = [
            RenderParam {
                kind: RENDER_API_TYPE,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            RenderParam::value(RENDER_OPENGL_INIT, &mut init),
            RenderParam::end(),
        ];
        let mut render = ptr::null_mut();
        // SAFETY: The GL context is current, these params match the OpenGL ABI and the resolver
        // remains valid through Engine. The renderer must be created before issuing loadfile.
        api.check(unsafe {
            (api.mpv_render_context_create)(&mut render, self.handle.as_ptr(), params.as_mut_ptr())
        })?;
        self.render = NonNull::new(render);
        let render = self
            .render
            .ok_or("libmpv did not create an OpenGL renderer.")?;
        let data = ptr::from_ref(self.callback.as_ref()).cast_mut().cast();
        // SAFETY: The render context is live and the boxed callback data outlives it.
        unsafe {
            (api.mpv_render_context_set_update_callback)(render.as_ptr(), Some(wakeup), data)
        };
        Ok(())
    }

    fn command(&self, reply: u64, args: &[*const c_char]) -> Result<()> {
        let api = &self.engine.api;
        // SAFETY: Callers supply live C strings in a null-terminated array. mpv copies the
        // arguments before returning; the handle and library remain live.
        api.check(unsafe { (api.mpv_command_async)(self.handle.as_ptr(), reply, args.as_ptr()) })
    }

    fn dimension(&self, name: &CStr) -> Option<c_int> {
        let mut value = 0_i64;
        // SAFETY: The handle is initialized, name is terminated and value matches INT64.
        let code = unsafe {
            (self.engine.api.mpv_get_property)(
                self.handle.as_ptr(),
                name.as_ptr(),
                FORMAT_INT64,
                ptr::from_mut(&mut value).cast(),
            )
        };
        (code >= 0)
            .then(|| c_int::try_from(value).ok().filter(|&size| size > 0))
            .flatten()
    }

    fn number(&self, name: &CStr) -> Option<f64> {
        let mut value = 0.0_f64;
        // SAFETY: The handle is live and value matches the DOUBLE format.
        let code = unsafe {
            (self.engine.api.mpv_get_property)(
                self.handle.as_ptr(),
                name.as_ptr(),
                FORMAT_DOUBLE,
                ptr::from_mut(&mut value).cast(),
            )
        };
        (code >= 0 && value.is_finite() && value > 0.0).then_some(value)
    }

    fn flag(&self, name: &CStr) -> bool {
        let mut value: c_int = 0;
        // SAFETY: A FLAG is returned in a C int allocated by the caller.
        let code = unsafe {
            (self.engine.api.mpv_get_property)(
                self.handle.as_ptr(),
                name.as_ptr(),
                FORMAT_FLAG,
                ptr::from_mut(&mut value).cast(),
            )
        };
        code >= 0 && value != 0
    }

    fn text(&self, name: &CStr) -> Option<String> {
        let api = &self.engine.api;
        // SAFETY: mpv returns null or a terminated UTF-8 string released with mpv_free.
        unsafe {
            let value = NonNull::new((api.mpv_get_property_string)(
                self.handle.as_ptr(),
                name.as_ptr(),
            ))?;
            let text = CStr::from_ptr(value.as_ptr())
                .to_string_lossy()
                .into_owned();
            (api.mpv_free)(value.as_ptr().cast());
            Some(text)
        }
    }

    fn read_metadata(&self) -> Result<Metadata> {
        if self.dimension(c"current-tracks/video/id").is_none() {
            return Err("This file has no image or video track.".into());
        }
        let video = !self.flag(c"current-tracks/video/image");
        let resolution = self
            .display_extent()
            .or_else(|| Some([self.dimension(c"width")?, self.dimension(c"height")?]));
        Ok(Metadata {
            video,
            audio: self.dimension(c"current-tracks/audio/id").is_some(),
            duration: video.then(|| self.number(c"duration")).flatten(),
            resolution,
            frame_rate: video
                .then(|| {
                    self.number(c"container-fps")
                        .or_else(|| self.number(c"estimated-vf-fps"))
                })
                .flatten(),
            codec: self.text(c"video-format"),
            container: self.text(c"file-format"),
        })
    }

    pub fn metadata(&self) -> Option<&Metadata> {
        self.metadata.as_ref()
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn position(&self) -> f64 {
        self.position
    }

    pub fn at_end(&self) -> bool {
        self.eof
    }

    pub fn is_busy(&self) -> bool {
        self.motion.is_some()
    }

    pub fn is_paused(&self) -> bool {
        self.paused && self.pause_confirmed
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<()> {
        if paused != self.paused {
            self.set_flag(c"pause", paused)?;
            self.paused = paused;
        }
        Ok(())
    }

    pub fn set_muted(&mut self, muted: bool) -> Result<()> {
        if muted != self.muted {
            self.set_flag(c"mute", muted)?;
            self.muted = muted;
        }
        Ok(())
    }

    fn set_flag(&self, name: &CStr, value: bool) -> Result<()> {
        let value = if value { c"yes" } else { c"no" };
        self.set_property(name, value)
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<()> {
        if speed != self.speed {
            let value = CString::new(speed.to_string()).map_err(|error| error.to_string())?;
            self.set_property(c"speed", &value)?;
            self.speed = speed;
        }
        Ok(())
    }

    fn set_property(&self, name: &CStr, value: &CStr) -> Result<()> {
        self.command(
            0,
            &[c"set".as_ptr(), name.as_ptr(), value.as_ptr(), ptr::null()],
        )
    }

    pub fn seek(&mut self, position: f64, now: Instant) -> Result<()> {
        let position = self
            .metadata
            .as_ref()
            .map_or(position, |media| media.seek_position(position));
        if (self.position - position).abs() < 0.001 && !self.eof {
            return Ok(());
        }
        let position = CString::new(format!("{position:.6}")).map_err(|error| error.to_string())?;
        self.command(
            MOVE_REPLY,
            &[
                c"seek".as_ptr(),
                position.as_ptr(),
                c"absolute+exact".as_ptr(),
                ptr::null(),
            ],
        )?;
        self.motion = Some(Motion {
            kind: MotionKind::Seek { started: false },
            deadline: now + Duration::from_secs(1),
        });
        Ok(())
    }

    pub fn step(&mut self, direction: Direction, now: Instant) -> Result<()> {
        let command = match direction {
            Direction::Next if !self.eof => c"frame-step",
            Direction::Previous if self.position > 0.0 => c"frame-back-step",
            _ => return Ok(()),
        };
        self.command(MOVE_REPLY, &[command.as_ptr(), ptr::null()])?;
        self.motion = Some(Motion {
            kind: MotionKind::Step {
                position: self.position,
            },
            deadline: now + Duration::from_secs(1),
        });
        Ok(())
    }

    fn apply_property(&mut self, event: &MpvEvent) {
        if event.data.is_null() {
            return;
        }
        // SAFETY: PROPERTY_CHANGE carries an mpv_event_property valid until the next wait.
        let property = unsafe { &*event.data.cast::<EventProperty>() };
        if property.data.is_null() {
            return;
        }
        match (event.reply_userdata, property.format) {
            (POSITION_PROPERTY, FORMAT_DOUBLE) => {
                // SAFETY: We verified the observed value is a DOUBLE.
                let current = unsafe { *property.data.cast::<f64>() };
                if current.is_finite() {
                    self.position = current.max(0.0);
                    if self.motion.as_ref().is_some_and(|motion| matches!(motion.kind, MotionKind::Step { position } if (position - self.position).abs() > 0.00001)) {
                        self.motion = None;
                    }
                }
            }
            (EOF_PROPERTY, FORMAT_FLAG) => {
                // SAFETY: We verified the observed value is a FLAG.
                self.eof = unsafe { *property.data.cast::<c_int>() } != 0;
            }
            (PAUSE_PROPERTY, FORMAT_FLAG) => {
                // SAFETY: We verified the observed value is a FLAG.
                self.pause_confirmed = unsafe { *property.data.cast::<c_int>() } != 0;
            }
            _ => {}
        }
    }

    pub fn extent(&self) -> Option<[c_int; 2]> {
        self.extent
    }

    fn display_extent(&self) -> Option<[c_int; 2]> {
        let width = self.dimension(c"dwidth")?;
        let height = self.dimension(c"dheight")?;
        let rotation = self.dimension(c"video-out-params/rotate").unwrap_or(0);
        // mpv's display dimensions account for pixel aspect, with rotation reported separately.
        Some(if rotation % 180 == 90 {
            [height, width]
        } else {
            [width, height]
        })
    }

    pub fn update(&mut self) -> Result<()> {
        let mut reconfigured = false;
        let mut refresh_metadata = false;
        loop {
            // SAFETY: We're the only event consumer for this handle. Events are valid until the next wait.
            let event = unsafe { &(*(self.engine.api.mpv_wait_event)(self.handle.as_ptr(), 0.0)) };
            match event.event_id {
                0 => break,
                FILE_LOADED => refresh_metadata = true,
                VIDEO_RECONFIG => reconfigured = true,
                SEEK => {
                    if let Some(Motion {
                        kind: MotionKind::Seek { started },
                        ..
                    }) = &mut self.motion
                    {
                        *started = true;
                    }
                }
                PLAYBACK_RESTART => {
                    refresh_metadata |= !self.ready;
                    reconfigured |= !self.ready;
                    self.ready = true;
                    if self.motion.as_ref().is_some_and(|motion| {
                        matches!(motion.kind, MotionKind::Seek { started: true })
                    }) {
                        self.motion = None;
                    }
                }
                PROPERTY_CHANGE => self.apply_property(event),
                COMMAND_REPLY if event.reply_userdata == LOAD_REPLY => {
                    self.engine.api.check(event.error)?
                }
                COMMAND_REPLY if event.reply_userdata == MOVE_REPLY && event.error < 0 => {
                    self.motion = None
                }
                END_FILE if !event.data.is_null() => {
                    // SAFETY: END_FILE carries an mpv_event_end_file. Only its C-layout prefix is needed.
                    let end = unsafe { &*event.data.cast::<EndFile>() };
                    if end.reason == END_ERROR {
                        return Err(self.engine.api.error(end.error));
                    }
                }
                _ => {}
            }
        }
        if self
            .motion
            .as_ref()
            .is_some_and(|motion| Instant::now() >= motion.deadline)
        {
            self.motion = None;
        }
        if refresh_metadata {
            self.metadata = Some(self.read_metadata()?);
        }
        let Some(render) = self.render.map(NonNull::as_ptr) else {
            return Ok(());
        };
        let api = &self.engine.api;
        // SAFETY: OpenGL is current and this update runs on the same thread as renderer creation.
        self.dirty |= unsafe { (api.mpv_render_context_update)(render) } & RENDER_UPDATE_FRAME != 0;
        if (reconfigured || (self.dirty && self.extent.is_none()))
            && let Some(extent) = self.display_extent()
            && self.extent != Some(extent)
        {
            self.extent = Some(extent);
            if let Some(metadata) = &mut self.metadata {
                metadata.resolution = Some(extent);
            }
            self.target = None;
            // A still frame may already have moved from mpv's pending queue to its current frame.
            // Render that frame even when there's no longer a RENDER_UPDATE_FRAME flag.
            self.dirty = true;
        }
        if self.dirty
            && let Some(extent) = self.extent
        {
            let target = match &mut self.target {
                Some(target) => target,
                slot => slot.insert(Target::new(&self.engine, extent)?),
            };
            let mut fbo = MpvFbo {
                fbo: target.fbo.0.get() as c_int,
                w: target.size[0],
                h: target.size[1],
                internal_format: glow::RGBA8 as c_int,
            };
            let mut block: c_int = 0;
            let mut flip: c_int = 1;
            let mut params = [
                RenderParam::value(RENDER_OPENGL_FBO, &mut fbo),
                RenderParam::value(RENDER_FLIP_Y, &mut flip),
                RenderParam::value(RENDER_BLOCK_FOR_TARGET_TIME, &mut block),
                RenderParam::end(),
            ];
            // SAFETY: The FBO is complete and belongs to the current GL context. mpv only
            // borrows the params for this call. Restore the default framebuffer before egui paints.
            let status = unsafe {
                let status = (api.mpv_render_context_render)(render, params.as_mut_ptr());
                self.engine.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                status
            };
            api.check(status)?;
            self.dirty = false;
        }
        Ok(())
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, filter: TextureFilter) -> bool {
        let Some(target) = &self.target else {
            return false;
        };
        let fbo = target.fbo;
        let [width, height] = target.size;
        let filter = match filter {
            TextureFilter::Nearest => glow::NEAREST,
            TextureFilter::Linear => glow::LINEAR,
        };
        painter.add(PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(move |info, painter| {
                let gl = painter.gl();
                let destination = painter.intermediate_fbo();
                let px = |points: f32| (points * info.pixels_per_point).round() as c_int;
                let screen_bottom = info.screen_size_px[1] as c_int;
                // SAFETY: eframe paints with the GL context current. The frame target remains
                // alive through paint, and eframe has already set the egui scissor rectangle.
                unsafe {
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, destination);
                    gl.blit_framebuffer(
                        0,
                        0,
                        width,
                        height,
                        px(rect.left()),
                        screen_bottom - px(rect.bottom()),
                        px(rect.right()),
                        screen_bottom - px(rect.top()),
                        glow::COLOR_BUFFER_BIT,
                        filter,
                    );
                    gl.bind_framebuffer(glow::FRAMEBUFFER, destination);
                }
            })),
        });
        true
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let api = &self.engine.api;
        // SAFETY: Drop is part of the GL-thread lifecycle. Stop callbacks before freeing their
        // data, free the renderer before the core and keep the DLL alive until both are gone.
        unsafe {
            (api.mpv_set_wakeup_callback)(self.handle.as_ptr(), None, ptr::null_mut());
            if let Some(render) = self.render {
                (api.mpv_render_context_set_update_callback)(
                    render.as_ptr(),
                    None,
                    ptr::null_mut(),
                );
                (api.mpv_render_context_free)(render.as_ptr());
            }
            (api.mpv_terminate_destroy)(self.handle.as_ptr());
        }
    }
}

struct Target {
    gl: Arc<glow::Context>,
    fbo: glow::Framebuffer,
    buffer: glow::Renderbuffer,
    size: [c_int; 2],
}

impl Target {
    fn new(engine: &Engine, [w, h]: [c_int; 2]) -> Result<Self> {
        let scale = (f64::from(engine.max_extent) / f64::from(w.max(h))).min(1.0);
        let size = [w, h].map(|n| (f64::from(n) * scale).round().max(1.0) as c_int);
        let gl = &engine.gl;
        // SAFETY: The root GL context is current and GL object creation and cleanup stay on it.
        unsafe {
            let fbo = gl.create_framebuffer()?;
            let buffer = match gl.create_renderbuffer() {
                Ok(buffer) => buffer,
                Err(error) => {
                    gl.delete_framebuffer(fbo);
                    return Err(error);
                }
            };
            let target = Self {
                gl: Arc::clone(gl),
                fbo,
                buffer,
                size,
            };
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, size[0], size[1]);
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(buffer),
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!(
                    "Could not allocate the {} × {} video framebuffer.",
                    size[0], size[1]
                ));
            }
            Ok(target)
        }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // SAFETY: Only Player owns this FBO, and it is dropped with the GL context current.
        unsafe {
            self.gl.delete_framebuffer(self.fbo);
            self.gl.delete_renderbuffer(self.buffer);
        }
    }
}

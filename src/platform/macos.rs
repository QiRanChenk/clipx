use std::ffi::c_void;

use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSPoint, NSRect, NSSize, NSString};

use super::{Anchor, FrontApp, PasteBlock};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> *const c_void;
    fn AXUIElementCopyAttributeValue(el: *const c_void, attr: CFStringRef, value: *mut *const c_void) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        el: *const c_void,
        attr: CFStringRef,
        param: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(el: *const c_void, seconds: f32) -> i32;
    fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
    fn AXUIElementSetAttributeValue(el: *const c_void, attr: CFStringRef, value: *const c_void) -> i32;
    fn AXValueGetValue(value: *const c_void, kind: u32, out: *mut c_void) -> bool;
    fn CFRelease(cf: *const c_void);
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRectRaw {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayBounds(display: u32) -> CGRectRaw;
    fn CGSessionCopyCurrentDictionary() -> CFDictionaryRef;
    fn CGGetDisplaysWithPoint(point: CGPoint, max: u32, displays: *mut u32, count: *mut u32) -> i32;
}

pub fn preferred_language() -> Option<String> {
    autoreleasepool(|_| unsafe {
        let langs: Option<Retained<NSArray<NSString>>> = msg_send![class!(NSLocale), preferredLanguages];
        langs.and_then(|l| l.firstObject()).map(|s| s.to_string())
    })
}

fn ns_str(obj: Option<Retained<NSString>>) -> String {
    obj.map(|s| s.to_string()).unwrap_or_default()
}

unsafe fn app_from_running(app: *mut AnyObject) -> Option<FrontApp> {
    if app.is_null() {
        return None;
    }
    unsafe {
        let bundle_id: Option<Retained<NSString>> = msg_send![app, bundleIdentifier];
        let name: Option<Retained<NSString>> = msg_send![app, localizedName];
        let url: *mut AnyObject = msg_send![app, bundleURL];
        let path: Option<Retained<NSString>> = if url.is_null() { None } else { msg_send![url, path] };
        let pid: i32 = msg_send![app, processIdentifier];
        let path = ns_str(path);
        let key = bundle_id.map(|s| s.to_string()).unwrap_or_else(|| path.clone());
        if key.is_empty() {
            return None;
        }
        let mut name = ns_str(name);
        if name.is_empty() {
            name = key.rsplit('.').next().unwrap_or(&key).to_string();
        }
        Some(FrontApp { key, name, path, pid: pid as i64 })
    }
}

pub fn frontmost_app() -> Option<FrontApp> {
    autoreleasepool(|_| unsafe {
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *mut AnyObject = msg_send![ws, frontmostApplication];
        app_from_running(app)
    })
}

pub fn own_app_key() -> String {
    autoreleasepool(|_| unsafe {
        let app: *mut AnyObject = msg_send![class!(NSRunningApplication), currentApplication];
        app_from_running(app).map(|a| a.key).unwrap_or_default()
    })
}

/// Regular (Dock-visible) running apps, for the block list picker.
pub fn running_apps() -> Vec<FrontApp> {
    autoreleasepool(|_| unsafe {
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let apps: Option<Retained<NSArray<AnyObject>>> = msg_send![ws, runningApplications];
        let mut out = Vec::new();
        if let Some(apps) = apps {
            for app in apps.iter() {
                let policy: isize = msg_send![&*app, activationPolicy];
                if policy != 0 {
                    continue;
                }
                if let Some(a) = app_from_running(Retained::as_ptr(&app) as *mut AnyObject) {
                    out.push(a);
                }
            }
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    })
}

/// Render the Finder icon of `path` into a 64×64 PNG.
pub fn save_app_icon(path: &str, out: &std::path::Path) -> bool {
    if path.is_empty() {
        return false;
    }
    autoreleasepool(|_| unsafe {
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let p = NSString::from_str(path);
        let image: *mut AnyObject = msg_send![ws, iconForFile: &*p];
        if image.is_null() {
            return false;
        }
        let px: isize = 64;
        let color_space = NSString::from_str("NSCalibratedRGBColorSpace");
        let rep: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
        let rep: *mut AnyObject = msg_send![rep,
            initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
            pixelsWide: px,
            pixelsHigh: px,
            bitsPerSample: 8isize,
            samplesPerPixel: 4isize,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: &*color_space,
            bytesPerRow: 0isize,
            bitsPerPixel: 0isize];
        if rep.is_null() {
            return false;
        }
        let ctx: *mut AnyObject = msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: rep];
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: ctx];
        let rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(px as f64, px as f64));
        let zero = NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.));
        // NSCompositingOperationSourceOver = 2
        let _: () = msg_send![image, drawInRect: rect, fromRect: zero, operation: 2usize, fraction: 1.0f64];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        let props = NSDictionary::<NSString, AnyObject>::new();
        // NSBitmapImageFileTypePNG = 4
        let data: Option<Retained<NSData>> = msg_send![rep, representationUsingType: 4usize, properties: &*props];
        let _: () = msg_send![rep, release];
        match data {
            Some(d) => std::fs::write(out, d.to_vec()).is_ok(),
            None => false,
        }
    })
}

/// CoreGraphics display id under the mouse; matches gpui's macOS `DisplayId`.
pub fn cursor_display_id() -> Option<u64> {
    let src = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let ev = CGEvent::new(src).ok()?;
    let p = ev.location();
    let mut ids = [0u32; 4];
    let mut count = 0u32;
    let err = unsafe { CGGetDisplaysWithPoint(p, 4, ids.as_mut_ptr(), &mut count) };
    if err == 0 && count > 0 { Some(ids[0] as u64) } else { None }
}

pub fn needs_accessibility() -> bool {
    true
}

pub fn accessibility_trusted(prompt: bool) -> bool {
    unsafe {
        if !prompt {
            return AXIsProcessTrusted();
        }
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let dict = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), CFBoolean::true_value().as_CFType())]);
        AXIsProcessTrustedWithOptions(dict.as_concrete_TypeRef())
    }
}

pub fn open_accessibility_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

pub fn screen_locked() -> bool {
    unsafe {
        let d = CGSessionCopyCurrentDictionary();
        if d.is_null() {
            return false;
        }
        let dict: CFDictionary<CFString, CFType> = CFDictionary::wrap_under_create_rule(d);
        dict.find(CFString::from_static_string("CGSSessionScreenIsLocked"))
            .and_then(|v| v.downcast::<CFBoolean>())
            .map(bool::from)
            .unwrap_or(false)
    }
}

static PREV_PID: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn own_pid() -> i64 {
    std::process::id() as i64
}

/// Remember the app the user was in, so focus can be handed back before pasting.
pub fn remember_foreground() {
    if let Some(a) = frontmost_app() {
        if a.pid != own_pid() {
            PREV_PID.store(a.pid, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Re-activate the remembered app (no-op when it is already frontmost).
pub fn restore_foreground() {
    let pid = PREV_PID.load(std::sync::atomic::Ordering::SeqCst);
    if pid <= 0 {
        return;
    }
    autoreleasepool(|_| unsafe {
        let app: *mut AnyObject =
            msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid as i32];
        if !app.is_null() {
            // NSApplicationActivateIgnoringOtherApps
            let _: bool = msg_send![app, activateWithOptions: 2usize];
        }
    })
}

/// True once none of our windows holds keyboard focus and another app is frontmost,
/// i.e. a synthetic ⌘V will land in the user's app rather than in clipx.
pub fn focus_released() -> bool {
    let key_ours = autoreleasepool(|_| unsafe {
        let nsapp: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let key: *mut AnyObject = msg_send![nsapp, keyWindow];
        !key.is_null()
    });
    !key_ours && frontmost_app().map(|a| a.pid != own_pid()).unwrap_or(false)
}

/// Give up keyboard focus without hiding the window (pinned panel / sticky notes):
/// ordering out moves key status back to the active app, then we re-show without key.
pub fn yield_focus(window: &gpui::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { return };
    struct SendPtr(*mut AnyObject);
    unsafe impl Send for SendPtr {}
    let view = SendPtr(h.ns_view.as_ptr() as *mut AnyObject);
    dispatch2::DispatchQueue::main().exec_async(move || unsafe {
        let view = view;
        let win: *mut AnyObject = msg_send![view.0, window];
        if win.is_null() {
            return;
        }
        let is_key: bool = msg_send![win, isKeyWindow];
        if is_key {
            let _: () = msg_send![win, orderOut: std::ptr::null_mut::<AnyObject>()];
            let _: () = msg_send![win, orderFrontRegardless];
        }
    });
}

/// Non-activating windows on macOS never take focus from the user's app.
pub fn make_no_activate(_window: &gpui::Window) {}

pub fn can_paste() -> Result<(), PasteBlock> {
    if !accessibility_trusted(false) {
        return Err(PasteBlock::NoPermission);
    }
    if unsafe { IsSecureEventInputEnabled() } {
        return Err(PasteBlock::SecureInput);
    }
    match frontmost_app() {
        Some(a) if a.pid != own_pid() => Ok(()),
        _ => Err(PasteBlock::NoTarget),
    }
}

fn to_anchor(x: f64, y: f64, w: f64, h: f64) -> Option<Anchor> {
    let mut ids = [0u32; 2];
    let mut count = 0u32;
    let p = CGPoint::new(x + 1.0, y + 1.0);
    if unsafe { CGGetDisplaysWithPoint(p, 2, ids.as_mut_ptr(), &mut count) } != 0 || count == 0 {
        return None;
    }
    let b = unsafe { CGDisplayBounds(ids[0]) };
    Some(Anchor { display: ids[0] as u64, x: (x - b.x) as f32, y: (y - b.y) as f32, w: w as f32, h: h as f32 })
}

unsafe fn ax_attr(el: *const c_void, name: &str) -> Option<*const c_void> {
    let key = CFString::new(name);
    let mut v: *const c_void = std::ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(el, key.as_concrete_TypeRef(), &mut v) };
    if err == 0 && !v.is_null() { Some(v) } else { None }
}

/// Where the text caret of the focused app is, like an input method does.
pub fn caret_anchor() -> Option<Anchor> {
    if !accessibility_trusted(false) {
        return None;
    }
    unsafe {
        let sys = AXUIElementCreateSystemWide();
        if sys.is_null() {
            return None;
        }
        AXUIElementSetMessagingTimeout(sys, 0.15);
        let result = (|| {
            let focused = match ax_attr(sys, "AXFocusedUIElement") {
                Some(f) => f,
                None => {
                    // Chromium / Electron apps only build their AX tree when asked to.
                    let pid = frontmost_app()?.pid as i32;
                    let app = AXUIElementCreateApplication(pid);
                    if app.is_null() {
                        return None;
                    }
                    let key = CFString::new("AXManualAccessibility");
                    AXUIElementSetAttributeValue(app, key.as_concrete_TypeRef(), CFBoolean::true_value().as_CFTypeRef());
                    let f = ax_attr(app, "AXFocusedUIElement");
                    CFRelease(app);
                    f?
                }
            };
            let mut out = None;
            if let Some(range) = ax_attr(focused, "AXSelectedTextRange") {
                let key = CFString::new("AXBoundsForRange");
                let mut v: *const c_void = std::ptr::null();
                if AXUIElementCopyParameterizedAttributeValue(focused, key.as_concrete_TypeRef(), range, &mut v) == 0 && !v.is_null() {
                    let mut r = CGRectRaw::default();
                    // kAXValueCGRectType = 3
                    if AXValueGetValue(v, 3, &mut r as *mut _ as *mut c_void) && (r.w > 0.0 || r.h > 0.0) && r.h < 200.0 {
                        out = to_anchor(r.x, r.y, r.w.max(1.0), r.h.max(16.0));
                    }
                    CFRelease(v);
                }
                CFRelease(range);
            }
            if out.is_none() {
                // fall back to the focused control itself when it is small (a text field)
                if let (Some(pos), Some(size)) = (ax_attr(focused, "AXPosition"), ax_attr(focused, "AXSize")) {
                    let mut p = (0f64, 0f64);
                    let mut sz = (0f64, 0f64);
                    // kAXValueCGPointType = 1, kAXValueCGSizeType = 2
                    if AXValueGetValue(pos, 1, &mut p as *mut _ as *mut c_void)
                        && AXValueGetValue(size, 2, &mut sz as *mut _ as *mut c_void)
                        && sz.1 > 0.0
                        && sz.1 < 80.0
                    {
                        out = to_anchor(p.0, p.1, sz.0.min(40.0), sz.1);
                    }
                    CFRelease(pos);
                    CFRelease(size);
                }
            }
            CFRelease(focused);
            out
        })();
        CFRelease(sys);
        result
    }
}

pub fn pointer_anchor() -> Option<Anchor> {
    let src = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let p = CGEvent::new(src).ok()?.location();
    to_anchor(p.x, p.y, 1.0, 16.0)
}

pub fn simulate_paste() {
    const KEY_V: u16 = 9;
    let Ok(src) = CGEventSource::new(CGEventSourceStateID::CombinedSessionState) else { return };
    for down in [true, false] {
        if let Ok(ev) = CGEvent::new_keyboard_event(src.clone(), KEY_V, down) {
            ev.set_flags(CGEventFlags::CGEventFlagCommand);
            ev.post(CGEventTapLocation::HID);
        }
    }
}

/// Resize the native window horizontally around its center (animated).
pub fn set_window_width_centered(window: &gpui::Window, width: f32) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { return };
    struct SendPtr(*mut AnyObject);
    unsafe impl Send for SendPtr {}
    let view = SendPtr(h.ns_view.as_ptr() as *mut AnyObject);
    // Resizing synchronously re-enters gpui (windowDidResize) while the app is
    // borrowed; hop to the next main-queue turn instead.
    dispatch2::DispatchQueue::main().exec_async(move || unsafe {
        let view = view;
        let win: *mut AnyObject = msg_send![view.0, window];
        if win.is_null() {
            return;
        }
        let frame: NSRect = msg_send![win, frame];
        let cx = frame.origin.x + frame.size.width / 2.0;
        let mut x = (cx - width as f64 / 2.0).round();
        let screen: *mut AnyObject = msg_send![win, screen];
        if !screen.is_null() {
            let vf: NSRect = msg_send![screen, visibleFrame];
            let max_x = vf.origin.x + vf.size.width - width as f64 - 8.0;
            x = x.min(max_x).max(vf.origin.x + 8.0);
        }
        let new = NSRect::new(NSPoint::new(x, frame.origin.y), NSSize::new(width as f64, frame.size.height));
        let _: () = msg_send![win, setFrame: new, display: true, animate: true];
    });
}

#[allow(dead_code)]
fn _unused(_: *mut c_void) {}

use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsInMirrorSet(display: u32) -> u32;
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
}

pub fn mirrored() -> bool {
    // SAFETY: Query only display configuration, without capturing screen contents.
    unsafe { CGDisplayIsInMirrorSet(CGMainDisplayID()) != 0 }
}

pub fn idle() -> bool {
    // Combined session, any input event. No keystrokes or event contents are read.
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
    idle_for_ten_minutes(seconds)
}

fn idle_for_ten_minutes(seconds: f64) -> bool {
    seconds.is_finite() && seconds >= 600.0
}

#[test]
fn idle_threshold_rejects_early_or_invalid_samples() {
    assert!(!idle_for_ten_minutes(599.99));
    assert!(!idle_for_ten_minutes(f64::INFINITY));
    assert!(idle_for_ten_minutes(600.0));
}

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

fn login_service() -> Retained<AnyObject> {
    // SAFETY: SMAppService.mainAppService is a retained-by-caller class property on macOS 13+.
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}

pub fn login_status() -> isize {
    // SAFETY: SMAppServiceStatus is an NSInteger.
    unsafe { msg_send![&*login_service(), status] }
}

pub fn set_login(enable: bool) -> bool {
    if enable == (login_status() == 1) {
        return true;
    }
    let service = login_service();
    let error = std::ptr::null_mut::<*mut AnyObject>();
    // SAFETY: Both selectors return BOOL and accept a nullable NSError **.
    unsafe {
        if enable {
            msg_send![&*service, registerAndReturnError: error]
        } else {
            msg_send![&*service, unregisterAndReturnError: error]
        }
    }
}

fn output(tool: &str, args: &[&str]) -> Option<String> {
    let result = std::process::Command::new(tool)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| String::from_utf8_lossy(&result.stdout).into_owned())
}

pub fn night_window(start: usize, end: usize) -> bool {
    output("/bin/date", &["+%H"])
        .and_then(|s| s.trim().parse::<u8>().ok())
        .is_some_and(|hour| in_window(hour as usize, start, end))
}

pub fn on_ac() -> bool {
    output("/usr/bin/pmset", &["-g", "batt"]).is_some_and(|s| {
        s.lines()
            .next()
            .is_some_and(|line| line.contains("'AC Power'"))
    })
}

fn in_window(hour: usize, start: usize, end: usize) -> bool {
    if start < end {
        (start..end).contains(&hour)
    } else {
        hour >= start || hour < end
    }
}
#[test]
fn overnight() {
    assert!(in_window(23, 22, 6));
    assert!(in_window(0, 22, 6));
    assert!(!in_window(6, 22, 6));
    assert!(!in_window(21, 22, 6));
    assert!(in_window(1, 1, 6));
    assert!(in_window(12, 0, 0));
}

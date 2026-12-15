use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
}

pub fn idle() -> bool {
    // Combined session, any input event. No keystrokes or event contents are read.
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
    seconds.is_finite() && seconds >= 600.0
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

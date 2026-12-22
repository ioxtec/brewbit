//! Main-thread bridge to the copy of Sparkle embedded in Brewbit.app.
use crate::i18n as tr;
use block2::{Block, RcBlock};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSBundle, NSString, NSUserDefaults, ns_string};
use std::cell::{Cell, OnceCell, RefCell};

#[derive(Default)]
pub struct Updater {
    controller: OnceCell<Retained<AnyObject>>,
    pending: RefCell<Option<RcBlock<dyn Fn()>>>,
    manual: Cell<bool>,
    restarting: Cell<bool>,
}

pub fn version() -> String {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(ns_string!("CFBundleShortVersionString"))
        .and_then(|v| v.downcast::<NSString>().ok())
        .map_or_else(|| env!("CARGO_PKG_VERSION").into(), |v| v.to_string())
}

pub fn idle_only() -> bool {
    !NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("RestartWhileActive"))
}

fn ready(busy: bool, manual: bool, automatic: bool, idle_only: bool, idle: bool) -> bool {
    !busy && (manual || (automatic && (!idle_only || idle)))
}

impl Updater {
    pub fn start(&self, delegate: &AnyObject, verify: bool) -> bool {
        let main = NSBundle::mainBundle();
        if main
            .objectForInfoDictionaryKey(ns_string!("SUPublicEDKey"))
            .is_none()
        {
            return false;
        }
        let Some(dir) = main.privateFrameworksPath() else {
            return false;
        };
        let path = NSString::from_str(&format!("{dir}/Sparkle.framework"));
        let Some(bundle) = NSBundle::bundleWithPath(&path) else {
            return false;
        };
        // SAFETY: Load only the bundled framework. The delegate lives for the app's lifetime.
        unsafe {
            if !bundle.load() {
                return false;
            }
            let Some(class) = AnyClass::get(c"SPUStandardUpdaterController") else {
                return false;
            };
            let obj: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            let controller: Retained<AnyObject> = msg_send![obj,
                initWithStartingUpdater: false, updaterDelegate: delegate,
                userDriverDelegate: Option::<&AnyObject>::None];
            let controller = self.controller.get_or_init(|| controller);
            let updater: Retained<AnyObject> = msg_send![controller, updater];
            if verify {
                let interval: f64 = msg_send![&*updater, updateCheckInterval];
                return interval > 0.;
            }
            let _: () = msg_send![controller, startUpdater];
        }
        true
    }

    fn engine(&self) -> Option<Retained<AnyObject>> {
        // SAFETY: Only SPUStandardUpdaterController instances are stored here.
        self.controller
            .get()
            .map(|c| unsafe { msg_send![c, updater] })
    }

    pub fn last_check(&self) -> String {
        let Some(engine) = self.engine() else {
            return tr::no_sparkle().into();
        };
        // SAFETY: SPUUpdater.lastUpdateCheckDate is a nullable NSDate.
        let date: Option<Retained<objc2_foundation::NSDate>> =
            unsafe { msg_send![&*engine, lastUpdateCheckDate] };
        date.map(|d| {
            crate::progress::date(Some((d.timeIntervalSince1970() as i64).to_string().into()))
        })
        .unwrap_or_else(|| tr::never().into())
    }

    pub fn enabled(&self) -> bool {
        self.engine().is_some_and(|u| unsafe {
            let checks: bool = msg_send![&*u, automaticallyChecksForUpdates];
            let downloads: bool = msg_send![&*u, automaticallyDownloadsUpdates];
            checks && downloads
        })
    }

    pub fn configure(&self, enabled: bool, idle: bool) {
        NSUserDefaults::standardUserDefaults()
            .setBool_forKey(!idle, ns_string!("RestartWhileActive"));
        if let Some(u) = self.engine() {
            // SAFETY: These SPUUpdater setters persist user choices in the host defaults.
            unsafe {
                let _: () = msg_send![&*u, setAutomaticallyChecksForUpdates: enabled];
                let _: () = msg_send![&*u, setAutomaticallyDownloadsUpdates: enabled];
            }
        }
    }

    pub fn mark_restarting(&self) {
        self.restarting.set(true);
    }

    pub fn restarting(&self) -> bool {
        self.restarting.get()
    }

    pub fn can_check(&self) -> bool {
        !self.restarting()
            && (self.pending.borrow().is_some()
                || self
                    .engine()
                    .is_some_and(|u| unsafe { msg_send![&*u, canCheckForUpdates] }))
    }

    pub fn pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    pub fn check(&self) {
        if !self.can_check() {
            return;
        }
        if self.pending() {
            self.manual.set(true);
            self.resume(false);
        } else if let Some(u) = self.engine() {
            // SAFETY: Called on the main thread in response to a menu action.
            unsafe {
                let _: () = msg_send![&*u, checkForUpdates];
            }
        }
    }

    pub fn defer(&self, handler: &Block<dyn Fn()>, manual: bool) {
        self.manual.set(manual);
        self.pending.replace(Some(handler.copy()));
    }

    pub fn reset(&self) {
        self.pending.take();
        self.restarting.set(false);
    }

    pub fn resume(&self, busy: bool) {
        if !self.pending()
            || !ready(
                busy,
                self.manual.get(),
                self.enabled(),
                idle_only(),
                crate::platform::idle(),
            )
        {
            return;
        }
        if let Some(handler) = self.pending.take() {
            self.restarting.set(true);
            handler.call(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_updates_wait_for_inactivity_and_permission() {
        assert!(!ready(false, false, true, true, false));
        assert!(ready(false, false, true, true, true));
        assert!(ready(false, false, true, false, false));
        assert!(!ready(false, false, false, false, true));
    }
    #[test]
    fn manual_restart_still_respects_active_work() {
        assert!(!ready(true, true, true, false, true));
        assert!(!ready(true, false, true, true, true));
        assert!(ready(false, true, false, true, false));
    }
}

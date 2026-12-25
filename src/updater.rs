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

// SPUUserUpdateChoice from Sparkle's SPUUserUpdateState.h.
const INSTALL: isize = 1;
pub const DISMISS: isize = 2;
// SPUUserUpdateStageInstalling and SUNoUpdateError in Sparkle 2.
pub const INSTALLING: isize = 2;
pub const NO_UPDATE: isize = 1001;
type ChoiceReply = RcBlock<dyn Fn(isize)>;

#[derive(Default)]
pub struct Updater {
    engine: OnceCell<Retained<AnyObject>>,
    pending: RefCell<Option<RcBlock<dyn Fn()>>>,
    target: RefCell<String>,
    phase: Cell<&'static str>,
    pub busy: Cell<bool>,
    manual: Cell<bool>,
    offer: RefCell<Option<ChoiceReply>>,
    restarting: Cell<bool>,
}

pub fn version() -> String {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(ns_string!("CFBundleShortVersionString"))
        .and_then(|v| v.downcast::<NSString>().ok())
        .map_or_else(|| env!("CARGO_PKG_VERSION").into(), |v| v.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Automatic,
    SemiAutomatic,
    Manual,
}

impl Mode {
    pub fn from_index(index: isize) -> Self {
        match index {
            0 => Self::Automatic,
            1 => Self::SemiAutomatic,
            _ => Self::Manual,
        }
    }

    fn scheduled(self) -> bool {
        self != Self::Manual
    }

    fn may_restart(self, interacting: bool, idle: bool) -> bool {
        self == Self::Automatic && !interacting && idle
    }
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
            let Some(class) = AnyClass::get(c"SPUUpdater") else {
                return false;
            };
            let obj: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            // Use the panel as SPUUserDriver for both scheduled and explicit checks.
            let updater: Retained<AnyObject> = msg_send![obj,
                initWithHostBundle: &*main, applicationBundle: &*main,
                userDriver: delegate, delegate: delegate];
            let updater = self.engine.get_or_init(|| updater);
            if verify {
                let interval: f64 = msg_send![&**updater, updateCheckInterval];
                return interval > 0.;
            }
            let started: bool =
                msg_send![&**updater, startUpdater: std::ptr::null_mut::<*mut AnyObject>()];
            started
        }
    }

    fn engine(&self) -> Option<Retained<AnyObject>> {
        self.engine.get().cloned()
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

    pub fn phase(&self, item: &AnyObject, phase: &'static str) {
        // SAFETY: SPUUpdaterDelegate supplies an SUAppcastItem.
        let version: Retained<NSString> = unsafe { msg_send![item, displayVersionString] };
        self.target.replace(version.to_string());
        self.phase.set(phase);
    }
    pub fn details(&self) -> String {
        let target = self.target.borrow();
        if target.is_empty() {
            return self.phase.get().into();
        }
        let reason = if !self.pending() {
            self.phase.get()
        } else if self.busy.get() {
            tr::wait_task()
        } else if crate::settings::Preferences::load().paused() {
            tr::presentation()
        } else if self.mode() != Mode::Automatic {
            tr::ready_restart()
        } else if !crate::platform::idle() {
            tr::waiting_idle()
        } else if objc2_foundation::MainThreadMarker::new().is_some_and(|mtm| {
            let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
            app.keyWindow().is_some() || app.modalWindow().is_some()
        }) {
            tr::wait_ui()
        } else {
            tr::ready_restart()
        };
        format!("→ {target} · {reason}")
    }
    pub fn next_check(&self) -> String {
        let Some(engine) = self.engine() else {
            return String::new();
        };
        // SAFETY: SPUUpdater exposes NSDate and NSTimeInterval.
        let (date, interval): (Option<Retained<objc2_foundation::NSDate>>, f64) = unsafe {
            (
                msg_send![&*engine, lastUpdateCheckDate],
                msg_send![&*engine, updateCheckInterval],
            )
        };
        let Some(date) = date else {
            return String::new();
        };
        if !self.mode().scheduled() || self.has_update() {
            return String::new();
        }
        let stamp = (date.timeIntervalSince1970() + interval) as i64;
        format!(
            "{} · {}",
            tr::next_estimate(),
            crate::progress::date(Some(stamp.to_string().into()))
        )
    }
    pub fn status(&self) -> &'static str {
        if self.engine().is_none() {
            tr::no_sparkle()
        } else if self.pending() {
            tr::ready_restart()
        } else if self.mode().scheduled() {
            tr::auto_on()
        } else {
            tr::auto_off()
        }
    }

    pub fn mode(&self) -> Mode {
        // Preserve existing Sparkle opt-outs.
        if self.engine().is_some_and(|u| unsafe {
            let checks: bool = msg_send![&*u, automaticallyChecksForUpdates];
            !checks
        }) {
            return Mode::Manual;
        }
        if NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("ConfirmBrewbitRestart")) {
            Mode::SemiAutomatic
        } else {
            Mode::Automatic
        }
    }

    pub fn configure(&self, mode: Mode) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(
            mode == Mode::SemiAutomatic,
            ns_string!("ConfirmBrewbitRestart"),
        );
        if let Some(u) = self.engine() {
            let enabled = mode.scheduled();
            // SAFETY: Sparkle persists both values in the host defaults.
            unsafe {
                let _: () = msg_send![&*u, setAutomaticallyChecksForUpdates: enabled];
                let _: () = msg_send![&*u, setAutomaticallyDownloadsUpdates: enabled];
            }
        }
    }

    pub fn downloads_enabled(&self) -> bool {
        // SAFETY: SPUUpdater exposes this preference as BOOL.
        self.engine()
            .is_some_and(|u| unsafe { msg_send![&*u, automaticallyDownloadsUpdates] })
    }

    pub fn has_update(&self) -> bool {
        !self.restarting() && (self.pending() || !self.target.borrow().is_empty() || self.offered())
    }

    pub fn mark_restarting(&self) {
        self.restarting.set(true);
    }

    pub fn restarting(&self) -> bool {
        self.restarting.get()
    }

    pub fn can_check(&self) -> bool {
        if self.restarting() {
            return false;
        }
        if self.has_update() {
            return self.pending() && !self.restart_requested();
        }
        // Sparkle allows focusing an existing session, but we only start fresh checks.
        self.engine().is_some_and(|u| unsafe {
            let allowed: bool = msg_send![&*u, canCheckForUpdates];
            let active: bool = msg_send![&*u, sessionInProgress];
            allowed && !active
        })
    }

    pub fn pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    pub fn restart_requested(&self) -> bool {
        self.has_update() && self.manual.get()
    }

    pub fn install_pending(&self, busy: bool) {
        if self.pending() {
            self.manual.set(true);
            self.resume(busy, false);
        } else if self.has_update() {
            self.manual.set(true);
            if let Some(reply) = self.offer.take() {
                reply.call((INSTALL,));
            }
        }
    }

    pub fn offered(&self) -> bool {
        self.offer.borrow().is_some()
    }

    pub fn result(&self, message: &'static str) {
        self.reset();
        self.phase.set(message);
    }

    pub fn handle_offer(&self, reply: &Block<dyn Fn(isize)>, installing: bool, needs_click: bool) {
        if installing {
            // An install reply in this stage can quit the app immediately.
            self.stage(reply);
        } else if needs_click && !self.manual.get() {
            self.offer.replace(Some(reply.copy()));
        } else {
            reply.call((INSTALL,));
        }
    }

    pub fn stage(&self, reply: &Block<dyn Fn(isize)>) {
        let reply = reply.copy();
        let install = RcBlock::new(move || reply.call((INSTALL,)));
        self.defer(&install, false);
    }

    pub fn check(&self) {
        if !self.can_check() {
            return;
        }
        if self.pending() {
            self.install_pending(false);
        } else if let Some(u) = self.engine() {
            // SAFETY: Called on the main thread in response to a menu action.
            unsafe {
                let _: () = msg_send![&*u, checkForUpdates];
            }
        }
    }

    pub fn defer(&self, handler: &Block<dyn Fn()>, manual: bool) {
        self.offer.take();
        self.manual.set(manual || self.manual.get());
        self.pending.replace(Some(handler.copy()));
    }

    pub fn reset(&self) {
        self.offer.take();
        self.manual.set(false);
        self.target.borrow_mut().clear();
        self.phase.set("");
        self.pending.take();
        self.restarting.set(false);
    }

    pub fn resume(&self, busy: bool, interacting: bool) {
        if !self.pending() || busy {
            return;
        }
        if !self.manual.get()
            && !self
                .mode()
                .may_restart(interacting, crate::platform::idle())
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
    use std::rc::Rc;

    #[test]
    fn background_updates_respect_activity_and_preferences() {
        assert!(Mode::Automatic.scheduled());
        assert!(Mode::SemiAutomatic.scheduled());
        assert!(!Mode::Manual.scheduled());
        for mode in [Mode::Automatic, Mode::SemiAutomatic, Mode::Manual] {
            assert_eq!(Mode::from_index(mode as isize), mode);
            assert!(!mode.may_restart(true, true));
            assert!(!mode.may_restart(false, false));
            assert_eq!(mode.may_restart(false, true), mode == Mode::Automatic);
        }
    }

    #[test]
    fn download_starts_but_does_not_confirm_restart() {
        let updater = Updater::default();
        let choice = Rc::new(Cell::new(0));
        let result = choice.clone();
        let reply = RcBlock::new(move |value: isize| result.set(value));
        updater.handle_offer(&reply, false, false);
        assert_eq!(choice.replace(0), INSTALL);
        updater.stage(&reply);
        updater.resume(false, true);
        assert!(updater.pending());
        assert_eq!(choice.get(), 0);
        updater.install_pending(false);
        assert_eq!(choice.get(), INSTALL);
    }

    #[test]
    fn early_click_is_remembered_until_staging_and_worker_completion() {
        let updater = Updater::default();
        updater.target.replace("1.0.2".into());
        assert!(updater.has_update());
        assert!(!updater.can_check());
        updater.install_pending(false);
        let fired = Rc::new(Cell::new(0));
        let result = fired.clone();
        updater.stage(&RcBlock::new(move |value: isize| result.set(value)));
        updater.resume(true, false);
        assert_eq!(fired.get(), 0);
        updater.resume(false, true);
        assert_eq!(fired.get(), INSTALL);
        assert!(!updater.has_update());
    }

    #[test]
    fn declined_download_preference_waits_for_badge_and_errors_clear_it() {
        let updater = Updater::default();
        let choice = Rc::new(Cell::new(0));
        let result = choice.clone();
        let reply = RcBlock::new(move |value: isize| result.set(value));
        updater.handle_offer(&reply, false, true);
        assert_eq!(choice.get(), 0);
        updater.install_pending(false);
        assert_eq!(choice.get(), INSTALL);
        updater.result("failed");
        assert!(!updater.has_update());
        assert_eq!(updater.details(), "failed");
        updater.handle_offer(&reply, true, false);
        assert!(!updater.restart_requested());
        assert!(updater.pending());
    }

    #[test]
    fn reminder_is_replaced_by_a_single_staged_update() {
        let updater = Updater::default();
        updater.handle_offer(&RcBlock::new(|_: isize| {}), false, true);
        assert!(updater.has_update());
        assert!(!updater.pending());
        updater.defer(&RcBlock::new(|| {}), false);
        assert!(!updater.offered());
        assert!(updater.pending());
        updater.reset();
        assert!(!updater.has_update());
    }

    #[test]
    fn manual_restart_is_immediate_when_free() {
        let updater = Updater::default();
        let handler = RcBlock::new(|| {});
        updater.defer(&handler, false);
        updater.install_pending(false);
        assert!(updater.restarting());
        assert!(!updater.pending());
    }

    #[test]
    fn install_click_waits_for_work_and_only_runs_once() {
        let updater = Updater::default();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let handler = RcBlock::new(move || counter.set(counter.get() + 1));
        updater.defer(&handler, false);
        updater.resume(false, true);
        assert!(updater.pending());
        updater.install_pending(true);
        assert!(updater.restart_requested());
        assert_eq!(calls.get(), 0);
        updater.resume(false, false);
        updater.resume(false, false);
        assert_eq!(calls.get(), 1);
        assert!(updater.restarting());
        assert!(!updater.pending());
    }

    #[test]
    fn aborted_update_cannot_be_restarted_by_stale_click() {
        let updater = Updater::default();
        let handler = RcBlock::new(|| {});
        updater.defer(&handler, false);
        updater.reset();
        updater.install_pending(false);
        assert!(!updater.restarting());
        assert!(!updater.pending());
    }
}

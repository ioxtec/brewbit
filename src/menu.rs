use crate::brew::{self, Summary};
use crate::{brew::Trigger, platform, settings, settings::Preferences};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusItem,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSString, NSTimer};
use std::{
    cell::{Cell, RefCell},
    process::Command,
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

const IDLE_RETRY: Duration = Duration::from_secs(60);
type Worker = JoinHandle<Result<Summary, String>>;

struct State {
    status: Retained<NSStatusItem>,
    worker: RefCell<Option<Worker>>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    verify: bool,
    idle_deadline: Cell<Option<SystemTime>>,
}

define_class!(
    // SAFETY: NSObject has no extra subclass requirements. AppKit only calls us on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct Controller;

    impl Controller {
        #[unsafe(method(checkNow:))]
        fn check_now(&self, _sender: &AnyObject) {
            self.start(Trigger::Manual);
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: &AnyObject) {
            if settings::show(self.mtm()) { self.start(Trigger::Scheduled); }
        }

        #[unsafe(method(manageInstaller:))]
        fn manage_installer(&self, _sender: &AnyObject) {
            settings::manage_installer(self.mtm());
        }

        #[unsafe(method(openTerminal:))]
        fn open_terminal(&self, _sender: &AnyObject) {
            settings::open_terminal(self.mtm());
        }

        #[unsafe(method(openLog:))]
        fn open_log(&self, _sender: &AnyObject) {
            let _ = Command::new("/usr/bin/open").arg(brew::log_path()).status();
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            self.poll();
        }
    }
);

impl Controller {
    fn start(&self, trigger: Trigger) {
        let state = self.ivars();
        if state.worker.borrow().is_some() {
            return;
        }
        state.idle_deadline.set(None);
        let prefs = Preferences::load();
        self.render(
            "arrow.triangle.2.circlepath",
            "Sprawdzam Homebrew…",
            &[],
            true,
            false,
        );
        state
            .worker
            .replace(Some(thread::spawn(move || brew::check(trigger, prefs))));
        self.schedule(Duration::from_secs(2));
    }
    fn schedule(&self, delay: Duration) {
        if let Some(timer) = self.ivars().timer.take() {
            timer.invalidate();
        }
        // SAFETY: The main run loop retains the target and tick: accepts an NSTimer.
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                delay.as_secs_f64(),
                self,
                sel!(tick:),
                None,
                false,
            )
        };
        self.ivars().timer.replace(Some(timer));
    }

    fn poll(&self) {
        let state = self.ivars();
        let finished = state.worker.borrow().as_ref().map(Worker::is_finished);
        match finished {
            None if state
                .idle_deadline
                .get()
                .is_some_and(|deadline| SystemTime::now() < deadline)
                && !platform::idle() =>
            {
                return self.schedule(IDLE_RETRY);
            }
            None => return self.start(Trigger::Scheduled),
            Some(false) => return self.schedule(Duration::from_secs(2)),
            Some(true) => {}
        }
        let result = state
            .worker
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err("Błąd wątku Homebrew".into()));
        let waiting = result.as_ref().is_ok_and(|s| s.deferred);
        let interval = Preferences::load().interval();
        state
            .idle_deadline
            .set(waiting.then(|| SystemTime::now() + interval));
        self.schedule(if waiting { IDLE_RETRY } else { interval });
        match result {
            Err(e) => self.render("exclamationmark.triangle", &e, &[], false, false),
            Ok(summary) => self.show_summary(summary),
        }
        if state.verify {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }
    fn show_summary(&self, summary: Summary) {
        let (icon, title) = if summary.deferred {
            ("clock", "Czekam na 10 min bezczynności".to_owned())
        } else if summary.needs_admin {
            ("lock.circle", "Wymagana zgoda administratora".to_owned())
        } else if summary.failed {
            ("exclamationmark.triangle", "Błąd aktualizacji".to_owned())
        } else if !summary.remaining.is_empty() {
            (
                "arrow.down.circle",
                format!("Dostępne aktualizacje: {}", summary.remaining.len()),
            )
        } else {
            ("checkmark.circle", "Pakiety są aktualne".to_owned())
        };
        let mut lines = Vec::new();
        for p in summary.remaining {
            lines.push(p.description());
        }
        if !summary.updated.is_empty() {
            lines.push(format!("Zaktualizowano: {}", summary.updated.len()));
            lines.extend(summary.updated.iter().map(|p| p.description()));
        }
        self.render(icon, &title, &lines, false, summary.needs_admin);
        if summary.needs_admin && Preferences::load().open_terminal {
            settings::open_terminal(self.mtm());
        }
    }

    fn render(&self, icon: &str, title: &str, details: &[String], busy: bool, needs_admin: bool) {
        let mtm = self.mtm();
        let status = &self.ivars().status;
        if let Some(button) = status.button(mtm) {
            let tip = NSString::from_str(&format!("Brewbit · {title}"));
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(icon),
                Some(&tip),
            );
            button.setImage(image.as_deref());
            button.setToolTip(Some(&tip));
            button.setTitle(&NSString::from_str(if image.is_none() {
                "Brewbit"
            } else {
                ""
            }));
        }
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let add = |text: &str, action: Option<Sel>, enabled: bool| {
            let item = NSMenuItem::new(mtm);
            item.setTitle(&NSString::from_str(text));
            item.setEnabled(enabled);
            // SAFETY: Controller lives throughout the run loop. All actions accept one sender.
            unsafe {
                item.setAction(action);
                if action.is_some() && action != Some(sel!(terminate:)) {
                    item.setTarget(Some(self));
                }
            }
            menu.addItem(&item);
        };
        add(&format!("Brewbit  ·  {title}"), None, false);
        for line in details {
            add(line, None, false);
        }
        if !busy {
            let date = Command::new("/bin/date")
                .arg("+%H:%M")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                .unwrap_or_default();
            add(
                &format!(
                    "Ostatnia próba: {date}  ·  co {} godz.",
                    Preferences::load().hours
                ),
                None,
                false,
            );
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        if needs_admin {
            add(
                "Dokończ aktualizacje w Terminalu…",
                Some(sel!(openTerminal:)),
                true,
            );
        }
        add(
            "Pomocnik administratora…",
            Some(sel!(manageInstaller:)),
            !busy,
        );
        add("Ustawienia…", Some(sel!(openSettings:)), !busy);
        add("Sprawdź i uaktualnij", Some(sel!(checkNow:)), !busy);
        add(
            "Otwórz dziennik",
            Some(sel!(openLog:)),
            brew::log_path().exists(),
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add("Zakończ Brewbit", Some(sel!(terminate:)), !busy);
        status.setMenu(Some(&menu));
    }
}

pub fn run(verify: bool) {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let obj = Controller::alloc(mtm).set_ivars(State {
        status: NSStatusBar::systemStatusBar().statusItemWithLength(-1.0),
        worker: RefCell::new(None),
        timer: RefCell::new(None),
        verify,
        idle_deadline: Cell::new(None),
    });
    // SAFETY: Initialize NSObject exactly once and use a matching NSTimer selector.
    let controller: Retained<Controller> = unsafe { msg_send![super(obj), init] };
    if verify {
        settings::verify_dialog(mtm);
    }
    controller.start(if verify {
        Trigger::Verify
    } else {
        Trigger::Scheduled
    });
    app.run();
}

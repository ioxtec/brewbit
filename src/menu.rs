use crate::{brew::Trigger, platform, settings, settings::Preferences};
use crate::{
    brew::{self, Summary},
    browser::Browser,
    catalog::{self, App, Library},
};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSButton, NSImage, NSMenu, NSMenuItem,
    NSStatusBar, NSStatusItem,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSString, NSTimer};
use std::{
    cell::{Cell, OnceCell, RefCell},
    process::Command,
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

const IDLE_RETRY: Duration = Duration::from_secs(60);
struct Work {
    check: Option<Result<Summary, String>>,
    library: Result<Library, String>,
    message: String,
}
type Worker = JoinHandle<Work>;

struct State {
    status: Retained<NSStatusItem>,
    browser: OnceCell<Browser>,
    next: Cell<SystemTime>,
    previous: RefCell<Option<Result<Summary, String>>>,
    last_time: RefCell<String>,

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
        #[unsafe(method(browseApps:))]
        fn browse(&self, _sender:&AnyObject) { self.open_browser(false); }

        #[unsafe(method(suggestions:))]
        fn suggestions(&self, _sender:&AnyObject) { self.open_browser(true); }

        #[unsafe(method(filterApps:))]
        fn filter(&self, _sender:&AnyObject) { self.browser().filter(); }

        #[unsafe(method(changePage:))]
        fn page(&self, sender:&NSButton) { self.browser().page(sender.tag()); }

        #[unsafe(method(installApp:))]
        fn install(&self, sender:&NSButton) {
            if let Some(app)=self.browser().select(sender.tag(),self.mtm()){
                self.library_job(Some(app));
            }
        }

        #[unsafe(method(refreshApps:))]
        fn refresh(&self, _sender:&AnyObject) { self.library_job(None); }

        #[unsafe(method(installLog:))]
        fn install_log(&self, _sender:&AnyObject) {
            let _=Command::new("/usr/bin/open").arg(brew::log_path().with_file_name("Brewbit-install.log")).status();
        }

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
    fn browser(&self) -> &Browser {
        self.ivars()
            .browser
            .get_or_init(|| Browser::new(self, self.mtm()))
    }

    fn open_browser(&self, suggestions: bool) {
        self.browser().show(suggestions, self.mtm());
        self.library_job(None);
    }

    fn library_job(&self, app: Option<App>) {
        let state = self.ivars();
        if state.worker.borrow().is_some() {
            return;
        }
        let title = match &app {
            Some(a) => format!("Instaluję {}…", a.name),
            None => "Odświeżam katalog…".into(),
        };
        self.browser().update(true, &title);
        self.render("arrow.triangle.2.circlepath", &title, &[], true, false);
        state.worker.replace(Some(thread::spawn(move || {
            let message = app
                .map(|a| catalog::install(&a).unwrap_or_else(|e| e))
                .unwrap_or_default();
            Work {
                check: None,
                library: catalog::load(),
                message,
            }
        })));
        self.schedule(Duration::from_millis(400));
    }

    fn start(&self, trigger: Trigger) {
        let state = self.ivars();
        if state.worker.borrow().is_some() {
            return;
        }
        state.idle_deadline.set(None);
        let prefs = Preferences::load();
        self.browser()
            .update(true, "Sprawdzam dostępne aktualizacje…");
        self.render(
            "arrow.triangle.2.circlepath",
            "Sprawdzam Homebrew…",
            &[],
            true,
            false,
        );
        state.worker.replace(Some(thread::spawn(move || Work {
            check: Some(brew::check(trigger, prefs)),
            library: catalog::load(),
            message: String::new(),
        })));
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
            .unwrap_or_else(|_| Work {
                check: Some(Err("Błąd wątku Homebrew".into())),
                library: Err("Błąd odczytu katalogu".into()),
                message: String::new(),
            });
        let browser = self.browser();
        match result.library {
            Ok(data) => {
                browser.library.replace(data);
                browser.update(false, &result.message);
            }
            Err(error) => browser.update(false, &error),
        }
        let fresh = result.check.is_some();
        if let Some(check) = result.check {
            let waiting = check.as_ref().is_ok_and(|s| s.deferred);
            let deadline = SystemTime::now() + Preferences::load().interval();
            state.next.set(deadline);
            state.idle_deadline.set(waiting.then_some(deadline));
            state.previous.replace(Some(check));
            let date = Command::new("/bin/date")
                .arg("+%H:%M")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                .unwrap_or_default();
            state.last_time.replace(date);
        }
        let delay = state
            .next
            .get()
            .duration_since(SystemTime::now())
            .unwrap_or(Duration::from_secs(1));
        self.schedule(if state.idle_deadline.get().is_some() {
            IDLE_RETRY.min(delay)
        } else {
            delay
        });
        match state.previous.borrow().as_ref() {
            Some(Err(e)) => self.render("exclamationmark.triangle", e, &[], false, false),
            Some(Ok(summary)) => self.show_summary(summary, fresh),
            None => self.render("shippingbox", "Homebrew", &[], false, false),
        }
        if state.verify {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }
    fn show_summary(&self, summary: &Summary, fresh: bool) {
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
        for p in &summary.remaining {
            lines.push(p.description());
        }
        if !summary.updated.is_empty() {
            lines.push(format!("Zaktualizowano: {}", summary.updated.len()));
            lines.extend(summary.updated.iter().map(|p| p.description()));
        }
        self.render(icon, &title, &lines, false, summary.needs_admin);
        if fresh && summary.needs_admin && Preferences::load().open_terminal {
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
            let date = self.ivars().last_time.borrow();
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
        add("Szukaj aplikacji…", Some(sel!(browseApps:)), true);
        let suggestions = self.browser().library.borrow().suggestions;
        add(
            &format!("Do przejęcia przez Homebrew ({suggestions})…"),
            Some(sel!(suggestions:)),
            true,
        );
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
        if brew::log_path()
            .with_file_name("Brewbit-install.log")
            .exists()
        {
            add("Dziennik instalacji", Some(sel!(installLog:)), true);
        }
        add("Zakończ Brewbit", Some(sel!(terminate:)), !busy);
        status.setMenu(Some(&menu));
    }
}

pub fn run(verify: bool) {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let obj = Controller::alloc(mtm).set_ivars(State {
        browser: OnceCell::new(),
        next: Cell::new(SystemTime::now()),
        previous: RefCell::new(None),
        last_time: RefCell::new(String::new()),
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
    if std::env::args().any(|a| a == "--browser") {
        controller.browser().show(false, mtm);
    }
    app.run();
}

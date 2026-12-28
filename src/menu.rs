use crate::cleanup_ui::{self, Task};
use crate::i18n as tr;
use crate::{brew::Trigger, settings, settings::Preferences};
use crate::{
    brew::{self, Summary},
    browser::Browser,
    catalog::{self, App, Library},
};
use crate::{
    panel::Panel,
    progress::{Dashboard, Event, History},
};
use block2::Block;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::NSApplicationDelegate;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSButton, NSMenu, NSMenuItem,
    NSPopoverWillCloseNotification, NSSquareStatusItemLength, NSStatusBar, NSStatusItem,
};
use objc2_foundation::NSObjectProtocol;
use objc2_foundation::{MainThreadMarker, NSNotificationCenter, NSObject, NSString, NSTimer};
use std::{
    cell::{Cell, OnceCell, RefCell},
    process::Command,
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

const CONDITION_RETRY: Duration = Duration::from_secs(60);
struct Work {
    sources: Option<crate::sources::Report>,
    retryable: bool,
    check: Option<Result<Summary, String>>,
    library: Result<Library, String>,
    message: String,
}
enum Outcome {
    Standard(Box<Work>),
    Maintenance(crate::cleanup::Result<cleanup_ui::Preview>, bool),
}
type Worker = JoinHandle<Outcome>;

struct State {
    retries: Cell<usize>,
    rules: RefCell<Vec<crate::policy::Rule>>,
    updater: crate::updater::Updater,
    retry_scheduled: Cell<bool>,
    status: Retained<NSStatusItem>,
    panel: Panel,
    dashboard: RefCell<Dashboard>,
    events: RefCell<Option<Receiver<Event>>>,
    preview: Cell<bool>,
    browser: OnceCell<Browser>,
    next: Cell<SystemTime>,
    previous: RefCell<Option<Result<Summary, String>>>,
    last_time: RefCell<String>,

    overview: RefCell<Option<JoinHandle<Result<String, String>>>>,
    worker: RefCell<Option<Worker>>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    verify: bool,
    defer_deadline: Cell<Option<SystemTime>>,
}

define_class!(
    // SAFETY: NSObject has no extra subclass requirements. AppKit only calls us on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct Controller;

    unsafe impl NSObjectProtocol for Controller {}
    unsafe impl NSApplicationDelegate for Controller{
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn handle_reopen(&self,_app:&NSApplication,_visible:bool)->bool{
            self.ivars().status.setVisible(true);
            true
        }
    }
    impl Controller {
        #[unsafe(method(changeRule:))]
        fn change_rule(&self,sender:&NSMenuItem){
            let state=self.ivars();
            if state.worker.borrow().is_some(){return}
            if let Some(rule)=state.rules.borrow().get(sender.tag() as usize).cloned(){
                crate::policy::toggle(rule);
                self.start(Trigger::Preview);
            }
        }
        #[unsafe(method(updater:didFindValidUpdate:))]
        fn found(&self,_u:&AnyObject,item:&AnyObject){self.ivars().updater.phase(item,tr::found_self()); self.draw();}
        #[unsafe(method(updater:willDownloadUpdate:withRequest:))]
        fn downloading(&self,_u:&AnyObject,item:&AnyObject,_request:&AnyObject){self.ivars().updater.phase(item,tr::down_self()); self.draw();}
        #[unsafe(method(updater:didDownloadUpdate:))]
        fn downloaded(&self,_u:&AnyObject,item:&AnyObject){self.ivars().updater.phase(item,tr::got_self()); self.draw();}

        #[unsafe(method(panelWillClose:))]
        fn panel_will_close(&self, _notification: &AnyObject) {
            self.ivars().panel.stop_monitoring();
        }

        #[unsafe(method(togglePanel:))]
        fn toggle(&self,_sender:&AnyObject){ self.toggle_panel(); }

        #[unsafe(method(preview:))]
        fn preview(&self,_sender:&AnyObject){ self.start(Trigger::Preview); }

        #[unsafe(method(moreActions:))]
        fn more(&self,sender:&NSButton){ self.actions(sender); }

        #[unsafe(method(browseApps:))]
        fn browse(&self, _sender:&AnyObject) { self.open_browser(false); }

        #[unsafe(method(suggestions:))]
        fn suggestions(&self, _sender:&AnyObject) { self.open_browser(true); }

        #[unsafe(method(loadIcons:))]
        fn load_icons(&self, _timer: &NSTimer) { self.browser().load_icons(); }

        #[unsafe(method(inventoryOption:))]
        fn inventory_option(&self,sender:&NSButton){self.browser().inventory_option(sender.tag() as usize);}
        #[unsafe(method(changeSection:))]
        fn change_section(&self,sender:&NSButton){self.browser().section(sender.tag());}
        #[unsafe(method(inspectSecurity:))]
        fn inspect_security(&self,sender:&NSButton){
            let path=self.browser().library.borrow().apps.get(sender.tag() as usize).and_then(|a|a.local_path.clone());
            if let Some(path)=path{self.maintenance(Task::Privacy(path));}
        }
        #[unsafe(method(showDetails:))]
        fn show_details(&self,sender:&NSButton){self.browser().show_details(sender.tag() as usize);}
        #[unsafe(method(backToList:))]
        fn back_to_list(&self,_sender:&AnyObject){self.browser().back();}
        #[unsafe(method(openRepo:))]
        fn open_repo(&self,_sender:&AnyObject){self.browser().details.open_repo();}
        #[unsafe(method(filterApps:))]
        fn filter(&self, _sender:&AnyObject) { self.browser().filter(); }

        #[unsafe(method(browserScrolled:))]
        fn browser_scrolled(&self, _notification: &AnyObject) {
            if let Some(browser) = self.ivars().browser.get() {
                browser.scrolled();
            }
        }

        #[unsafe(method(visitWebsite:))]
        fn visit_website(&self, sender: &NSButton) { self.browser().visit_website(sender.tag()); }

        #[unsafe(method(launchApp:))]
        fn launch_app(&self, sender: &NSButton) { self.browser().launch(sender.tag()); }

        #[unsafe(method(smartClean:))]
        fn smart_clean(&self,_sender:&AnyObject){self.maintenance(Task::Scan);}
        #[unsafe(method(uninstallApp:))]
        fn uninstall_app(&self,sender:&NSButton){
            let app=self.browser().library.borrow().apps.get(sender.tag() as usize).cloned();
            if let Some(app)=app{self.maintenance(Task::Inspect(app));}
        }
        #[unsafe(method(favoriteApp:))]
        fn favorite(&self,sender:&NSButton){self.browser().toggle_pick(sender.tag(),true);}
        #[unsafe(method(queueApp:))]
        fn queue_app(&self,sender:&NSButton){self.browser().toggle_pick(sender.tag(),false);}
        #[unsafe(method(installQueue:))]
        fn install_queue(&self,_sender:&NSButton){
            if let Some(apps)=self.browser().confirm_queue(self.mtm()){self.library_job(apps,true);}
        }
        #[unsafe(method(installApp:))]
        fn install(&self, sender:&NSButton) {
            if let Some(app)=self.browser().select(sender.tag(),self.mtm()){
                self.library_job(vec![app],false);
            }
        }

        #[unsafe(method(refreshApps:))]
        fn refresh(&self, _sender:&AnyObject) { self.browser().refresh_ranking();self.library_job(vec![],false); }

        #[unsafe(method(installLog:))]
        fn install_log(&self, _sender:&AnyObject) {
            let _=Command::new("/usr/bin/open").arg(brew::log_path().with_file_name("Brewbit-install.log")).status();
        }

        #[unsafe(method(checkNow:))]
        fn check_now(&self, _sender: &AnyObject) {
            self.start(Trigger::Manual);
        }

        #[unsafe(method(rollbackApps:))]
        fn rollback_apps(&self,_sender:&AnyObject){self.maintenance(Task::RollbackList);}

        #[unsafe(method(backupProfiles:))]
        fn backup_profiles(&self, _sender:&AnyObject) {
            self.ivars().panel.close();
            if let Some(task)=crate::backup_ui::choose(self.mtm()){self.maintenance(task)}
        }

        #[unsafe(method(migratePackages:))]
        fn migrate(&self, _sender: &AnyObject) {
            self.ivars().panel.close();
            if let Some(task) = crate::migration_ui::choose(self.mtm()) {
                self.maintenance(task);
            }
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: &AnyObject) {
            self.ivars().panel.close();
            if self.ivars().worker.borrow().is_none() && settings::show(self.mtm(), &self.ivars().updater) { self.start(Trigger::Scheduled); }
        }

        #[unsafe(method(manageInstaller:))]
        fn manage_installer(&self, _sender: &AnyObject) {
            self.ivars().panel.close();
            settings::manage_installer(self.mtm());
        }

        #[unsafe(method(openTerminal:))]
        fn open_terminal(&self, _sender: &AnyObject) {
            self.ivars().panel.close();
            settings::open_terminal(self.mtm());
        }

        #[unsafe(method(updateSources:))]
        fn sources(&self,_sender:&AnyObject) {
            let state=self.ivars();
            state.panel.close();
            if state.worker.borrow().is_some(){return;}
            let report=state.dashboard.borrow().sources.clone();
            match crate::sources::ui::choose(self.mtm(),&report) {
                Some(crate::sources::ui::Choice::Check)=>self.start(Trigger::Preview),
                Some(crate::sources::ui::Choice::InstallMas)=>self.maintenance(Task::InstallMas),
                None=>{}
            }
        }

        #[unsafe(method(openSource:))]
        fn open_source(&self,sender:&NSButton) {
            let state=self.ivars();
            state.panel.close();
            let update=state.dashboard.borrow().sources.updates.get(sender.tag() as usize).cloned();
            if let Some(update)=update && !update.open(){
                let alert=objc2_app_kit::NSAlert::new(self.mtm());
                alert.setMessageText(&NSString::from_str(tr::cannot_open()));
                alert.runModal();
            }
        }

        #[unsafe(method(packageSecurity:))]
        fn package_security(&self,_sender:&AnyObject) {
            self.ivars().panel.close();
            if let Some(online)=crate::security_ui::choose(self.mtm()) {
                self.maintenance(Task::Security(online));
            }
        }

        #[unsafe(method(showDashboard:))]
        fn show_dashboard(&self,_sender:&AnyObject){
            self.ivars().panel.close();
            if self.ivars().overview.borrow().is_some(){return}
            self.ivars().overview.replace(Some(thread::spawn(crate::dashboard::load)));
            // SAFETY: The repeating main-loop timer retains the controller until completion.
            unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.12,self,sel!(overviewReady:),None,true
            ); }
        }

        #[unsafe(method(overviewReady:))]
        fn overview_ready(&self,timer:&NSTimer){
            let slot=&self.ivars().overview;
            if slot.borrow().as_ref().is_some_and(|job|!job.is_finished()){return}
            timer.invalidate();
            if let Some(job)=slot.take(){
                let result=job.join().unwrap_or_else(|_|Err(tr::dashboard_error().into()));
                cleanup_ui::present(self.mtm(),result.map(cleanup_ui::Preview::Dashboard));
            }
        }

        #[unsafe(method(quickSearch:))]
        fn quick_search(&self,_sender:&AnyObject){
            self.ivars().panel.close();
            crate::dashboard::search(self.mtm(),true);
        }

        #[unsafe(method(catalogQuery:))]
        fn catalog_query(&self,query:&NSString){
            self.open_browser(false);
            self.browser().set_query(query);
        }

        #[unsafe(method(showActivity:))]
        fn show_activity(&self,_sender:&AnyObject) {
            self.ivars().panel.close();
            crate::activity_ui::show(self.mtm());
        }

        #[unsafe(method(openLog:))]
        fn open_log(&self, _sender: &AnyObject) {
            self.ivars().panel.close();
            let _ = Command::new("/usr/bin/open").arg(brew::log_path()).status();
        }

        #[unsafe(method(installBrewbit:))]
        fn install_brewbit(&self, _sender: &AnyObject) {
            let state = self.ivars();
            state.panel.close();
            let busy = state.worker.borrow().is_some();
            state.updater.install_pending(busy);
            self.draw();
        }

        #[unsafe(method(checkBrewbit:))]
        fn check_brewbit(&self, _sender: &AnyObject) {
            self.ivars().panel.close();
            if self.ivars().worker.borrow().is_none() {
                self.ivars().updater.check();
                self.draw();
            }
        }

        #[unsafe(method(releaseNotes:))]
        fn release_notes(&self, _sender: &AnyObject) {
            let _ = Command::new("/usr/bin/open").arg("https://github.com/ioxtec/brewbit/releases").status();
        }

        // SPUUserDriver. Sparkle invokes these callbacks on the main thread.
        #[unsafe(method(showUpdatePermissionRequest:reply:))]
        fn permission(&self, _request: &AnyObject, reply: &Block<dyn Fn(*const AnyObject)>) {
            // The plist opts in. If that policy is absent, do not infer consent.
            unsafe {
                let class = objc2::runtime::AnyClass::get(c"SUUpdatePermissionResponse").unwrap();
                let obj: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
                let answer: Retained<AnyObject> = msg_send![obj, initWithAutomaticUpdateChecks: false, sendSystemProfile: false];
                reply.call((&*answer as *const AnyObject,));
            }
        }

        #[unsafe(method(showUserInitiatedUpdateCheckWithCancellation:))]
        fn begin_check(&self, _cancel: &Block<dyn Fn()>) {
            self.ivars().updater.result(tr::checking());
            self.draw();
        }

        #[unsafe(method(showUpdateFoundWithAppcastItem:state:reply:))]
        fn offer(&self, item: &AnyObject, state: &AnyObject, reply: &Block<dyn Fn(isize)>) {
            let updater = &self.ivars().updater;
            // SAFETY: Sparkle provides SUAppcastItem and SPUUserUpdateState.
            let (info, major, stage, initiated): (bool,bool,isize,bool) = unsafe {
                (msg_send![item, isInformationOnlyUpdate], msg_send![item, isMajorUpgrade],
                 msg_send![state, stage], msg_send![state, userInitiated])
            };
            if info {
                updater.result(tr::changes());
                reply.call((crate::updater::DISMISS,));
            } else {
                updater.phase(item, tr::found_self());
                updater.handle_offer(reply, stage == crate::updater::INSTALLING, major || (!initiated && !updater.downloads_enabled()));
                self.resume_if_ready();
            }
            self.draw();
        }

        #[unsafe(method(showReadyToInstallAndRelaunch:))]
        fn ready(&self, reply: &Block<dyn Fn(isize)>) {
            self.ivars().updater.stage(reply);
            self.resume_if_ready();
            self.draw();
        }

        #[unsafe(method(showUpdateNotFoundWithError:acknowledgement:))]
        fn current(&self, _error: &AnyObject, ack: &Block<dyn Fn()>) {
            self.ivars().updater.result(tr::current());
            ack.call(());
            self.draw();
        }

        #[unsafe(method(showUpdaterError:acknowledgement:))]
        fn update_error(&self, _error: &AnyObject, ack: &Block<dyn Fn()>) {
            self.ivars().updater.result(tr::update_failed());
            ack.call(());
            self.draw();
        }

        #[unsafe(method(showUpdateInstalledAndRelaunched:acknowledgement:))]
        fn installed(&self, _relaunched: bool, ack: &Block<dyn Fn()>) {
            self.ivars().updater.reset();
            ack.call(());
            self.draw();
        }

        // Delegate callbacks already report the phase. No separate progress window.
        #[unsafe(method(showUpdateReleaseNotesWithDownloadData:))]
        fn notes(&self, _data: &AnyObject) {}
        #[unsafe(method(showUpdateReleaseNotesFailedToDownloadWithError:))]
        fn notes_failed(&self, _error: &AnyObject) {}
        #[unsafe(method(showDownloadInitiatedWithCancellation:))]
        fn download_started(&self, _cancel: &Block<dyn Fn()>) {}
        #[unsafe(method(showDownloadDidReceiveExpectedContentLength:))]
        fn expected(&self, _length: u64) {}
        #[unsafe(method(showDownloadDidReceiveDataOfLength:))]
        fn received(&self, _length: u64) {}
        #[unsafe(method(showDownloadDidStartExtractingUpdate))]
        fn extracting(&self) {}
        #[unsafe(method(showExtractionReceivedProgress:))]
        fn extraction_progress(&self, _progress: f64) {}
        #[unsafe(method(showInstallingUpdateWithApplicationTerminated:retryTerminatingApplication:))]
        fn installing(&self, _terminated: bool, _retry: &Block<dyn Fn()>) {}
        #[unsafe(method(dismissUpdateInstallation))]
        fn dismiss_installation(&self) {}

        #[unsafe(method(updater:willInstallUpdateOnQuit:immediateInstallationBlock:))]
        fn on_download(&self, _updater: &AnyObject, _item: &AnyObject, handler: &block2::Block<dyn Fn()>) -> bool {
            self.ivars().updater.phase(_item,tr::got_self());
            self.ivars().updater.defer(handler, false);
            self.draw();
            self.resume_if_ready();
            true
        }

        #[unsafe(method(updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:))]
        fn postpone(&self, _updater: &AnyObject, _item: &AnyObject, handler: &block2::Block<dyn Fn()>) -> bool {
            let state = self.ivars();
            if state.worker.borrow().is_none() {
                state.updater.mark_restarting();
                false
            } else {
                state.updater.defer(handler, true);
                self.draw();
                self.retry_restart();
                true
            }
        }

        #[unsafe(method(updater:didAbortWithError:))]
        fn aborted(&self, _updater: &AnyObject, error: &objc2_foundation::NSError) {
            self.ivars().updater.result(if error.code() == crate::updater::NO_UPDATE { tr::current() } else { tr::update_failed() });
            self.draw();
        }

        #[unsafe(method(resumeUpdate:))]
        fn resume_update(&self, _timer: &NSTimer) {
            let state = self.ivars();
            state.retry_scheduled.set(false);
            if !state.updater.pending() {
                return;
            }
            let app = NSApplication::sharedApplication(self.mtm());
            let interacting = Preferences::load().paused() || state.panel.popover().isShown() || app.keyWindow().is_some() || app.modalWindow().is_some();
            let busy = state.worker.borrow().is_some();
            state.updater.resume(busy, interacting);
            if state.updater.pending() {
                self.retry_restart();
            }
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            self.poll();
        }
    }
);

impl Controller {
    fn resume_if_ready(&self) {
        let state = self.ivars();
        if state.updater.pending() {
            if state.updater.restart_requested() {
                let busy = state.worker.borrow().is_some();
                state.updater.resume(busy, false);
            }
            if state.updater.pending() {
                self.retry_restart();
            }
        }
    }

    fn retry_restart(&self) {
        if self.ivars().retry_scheduled.replace(true) {
            return;
        }
        // SAFETY: A one-shot main run loop timer retains its target until it fires.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                30.,
                self,
                sel!(resumeUpdate:),
                None,
                false,
            );
        }
    }

    fn browser(&self) -> &Browser {
        self.ivars()
            .browser
            .get_or_init(|| Browser::new(self, self.mtm()))
    }

    fn open_browser(&self, suggestions: bool) {
        self.ivars().panel.close();
        self.browser().show(suggestions, self.mtm());
        self.library_job(vec![], false);
    }

    fn maintenance(&self, task: Task) {
        let state = self.ivars();
        if state.worker.borrow().is_some() || state.updater.restarting() {
            return;
        }
        state.panel.close();
        let (refresh, title) = match &task {
            Task::RollbackList | Task::Rollback(_) | Task::Retention => {
                (false, tr::rollback_title())
            }
            Task::Privacy(_) => (false, tr::sec_scanning()),
            Task::Security(online) => (*online, tr::sec_scanning()),
            Task::Compare | Task::Sync(_) | Task::Profile(_) => (false, tr::backup_title()),
            Task::Export(_) | Task::Import(_) => (false, tr::migration()),
            Task::Restore(_) | Task::InstallMas => (true, tr::installing()),
            Task::Trash(..) => (false, tr::cleaning()),
            Task::Remove(_) | Task::Clean(_) => (true, tr::cleaning()),
            _ => (false, tr::scanning_clean()),
        };
        self.browser().update(true, title);
        state.dashboard.borrow_mut().begin(title, false);
        let (tx, rx) = mpsc::channel();
        state.events.replace(Some(rx));
        state.worker.replace(Some(thread::spawn(move || {
            Outcome::Maintenance(
                task.run(|text| {
                    let _ = tx.send(Event::SecurityProgress(text));
                }),
                refresh,
            )
        })));
        self.draw();
        self.schedule(Duration::from_millis(200));
    }

    fn finish_maintenance(
        &self,
        result: crate::cleanup::Result<cleanup_ui::Preview>,
        refresh: bool,
    ) {
        let state = self.ivars();
        if let Some(task) = cleanup_ui::present(self.mtm(), result) {
            self.maintenance(task);
            return;
        }
        self.browser().update(false, "");
        if let Some(previous) = state.previous.borrow().as_ref() {
            state
                .dashboard
                .borrow_mut()
                .finish(previous, &state.last_time.borrow());
        } else {
            state.dashboard.borrow_mut().busy = false;
        }
        self.draw();
        if state.updater.pending() && state.updater.restart_requested() {
            state.updater.resume(false, false);
            return;
        }
        if refresh {
            self.start(Trigger::Verify);
        } else {
            let delay = state
                .next
                .get()
                .duration_since(SystemTime::now())
                .unwrap_or(Duration::from_secs(1));
            self.schedule(if state.defer_deadline.get().is_some() {
                delay.min(CONDITION_RETRY)
            } else {
                delay
            });
        }
    }

    fn library_job(&self, apps: Vec<App>, queued: bool) {
        let state = self.ivars();
        if state.updater.restarting() || state.worker.borrow().is_some() {
            return;
        }
        let app = apps.first();
        let title = match app {
            Some(_) if queued => tr::install_queue().into(),
            Some(a) => tr::installing_app(&a.name),
            None => tr::refreshing().into(),
        };
        self.browser().update(true, &title);
        {
            let mut dashboard = state.dashboard.borrow_mut();
            dashboard.begin(&title, false);
            dashboard.installing = app.as_ref().map(|a| a.token.clone());
        }
        self.draw();
        let (tx, rx) = mpsc::channel();
        state.events.replace(Some(rx));
        state.worker.replace(Some(thread::spawn(move || {
            let message = if queued {
                crate::storefront::run(apps, |token, name| {
                    let _ = tx.send(Event::QueuedInstall(token, name));
                })
            } else {
                apps.first()
                    .map(|a| catalog::install(a).unwrap_or_else(|e| e))
                    .unwrap_or_default()
            };
            Outcome::Standard(Box::new(Work {
                sources: None,
                retryable: false,
                check: None,
                library: catalog::load(),
                message,
            }))
        })));
        self.schedule(Duration::from_millis(400));
    }

    fn start(&self, trigger: Trigger) {
        let state = self.ivars();
        if state.updater.restarting() || state.worker.borrow().is_some() {
            return;
        }
        let prefs = Preferences::load();
        state
            .preview
            .set(matches!(trigger, Trigger::Preview | Trigger::Verify));
        let (tx, rx) = mpsc::channel();
        state.events.replace(Some(rx));
        state.dashboard.borrow_mut().begin(tr::checking(), true);
        self.browser().update(true, tr::checking_available());
        self.draw();
        state.worker.replace(Some(thread::spawn(move || {
            if trigger == Trigger::Scheduled {
                crate::dashboard::refresh_widget();
                crate::rollback::prune()
            }
            let prefs = if trigger == Trigger::Scheduled && crate::backup::enabled() {
                crate::backup::scheduled();
                Preferences::load()
            } else {
                prefs
            };
            let mut retryable = false;
            let mut check = brew::check(
                trigger,
                prefs,
                |event| {
                    let _ = tx.send(event);
                },
                &mut retryable,
            );
            let mut message = String::new();
            if trigger == Trigger::Scheduled
                && check.as_ref().is_ok_and(|s| !s.failed && !s.needs_admin)
                && !prefs.paused()
                && let Err(e) = crate::cleanup::monthly()
            {
                message = e;
            }
            let mut library = catalog::load();
            let sources = if matches!(
                trigger,
                Trigger::Scheduled | Trigger::Preview | Trigger::Manual
            ) {
                let options = crate::sources::Options::load();
                if options.enabled() {
                    let _ = tx.send(Event::Sources);
                    let mut report = match &library {
                        Ok(lib) => crate::sources::scan(lib, options),
                        Err(_) => crate::sources::Report::unavailable(),
                    };
                    if options.allows(trigger, prefs.automatic)
                        && let (Ok(lib), Ok(summary)) = (&library, &mut check)
                    {
                        report.exclude_managed(lib);
                        if report.apply(
                            lib,
                            prefs,
                            trigger == Trigger::Manual,
                            &mut summary.deferred,
                            |name| {
                                let _ = tx.send(Event::SourceUpdate(name));
                            },
                        ) {
                            library = catalog::load();
                        }
                    }
                    Some(report)
                } else {
                    Some(Default::default())
                }
            } else {
                None
            };
            Outcome::Standard(Box::new(Work {
                sources,
                check: Some(check),
                retryable,
                library,
                message,
            }))
        })));
        self.schedule(Duration::from_millis(250));
    }

    fn toggle_panel(&self) {
        let s = self.ivars();
        if !s.panel.popover().isShown() {
            s.panel
                .render(self, &s.dashboard.borrow(), self.browser(), &s.updater);
        }
        s.panel.toggle(&s.status);
    }

    fn draw(&self) {
        let s = self.ivars();
        let hide = {
            let d = s.dashboard.borrow();
            crate::alerts::hidden()
                && !s.panel.popover().isShown()
                && !d.busy
                && !d.running
                && !d.error
                && !d.admin
                && d.queue.is_empty()
                && !d.sources.visible()
                && !s.updater.has_update()
        };
        s.status.setVisible(!hide);
        s.updater.busy.set(s.worker.borrow().is_some());
        let dashboard = s.dashboard.borrow();
        s.panel.update_status(&s.status, &dashboard);
        if s.panel.popover().isShown() {
            s.panel.render(self, &dashboard, self.browser(), &s.updater);
        }
    }

    fn receive(&self) {
        let state = self.ivars();
        let mut changed = false;
        if let Some(rx) = state.events.borrow().as_ref() {
            for event in rx.try_iter() {
                state.dashboard.borrow_mut().apply(event);
                changed = true;
            }
        }
        if changed {
            self.browser().progress(&state.dashboard.borrow().subtitle);
            self.draw();
        }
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

    fn blocker(&self) -> Option<brew::Wait> {
        if let Some(reason) = brew::blocker(Preferences::load(), crate::platform::idle) {
            return Some(reason);
        }
        let previous = self.ivars().previous.borrow();
        let summary = previous.as_ref()?.as_ref().ok()?;
        let mut apps = summary
            .remaining
            .iter()
            .filter(|p| !p.waiting_for.is_empty())
            .peekable();
        let external = &self.ivars().dashboard.borrow().sources;
        if (apps.peek().is_some() || !external.waiting.is_empty())
            && apps.all(|p| crate::policy::running(&p.waiting_for))
            && (external.waiting.is_empty() || external.waiting_on_apps())
        {
            return Some(brew::Wait::Running);
        }
        None
    }
    fn poll(&self) {
        let state = self.ivars();
        let finished = state.worker.borrow().as_ref().map(Worker::is_finished);
        match finished {
            None => {
                if state
                    .defer_deadline
                    .get()
                    .is_some_and(|deadline| SystemTime::now() < deadline)
                    && let Some(reason) = self.blocker()
                {
                    let mut previous = state.previous.borrow_mut();
                    if let Some(Ok(summary)) = previous.as_mut()
                        && summary.deferred != Some(reason)
                    {
                        summary.deferred = Some(reason);
                        drop(previous);
                        if let Some(result) = state.previous.borrow().as_ref() {
                            state
                                .dashboard
                                .borrow_mut()
                                .finish(result, &state.last_time.borrow());
                        }
                        self.draw();
                    }
                    return self.schedule(CONDITION_RETRY);
                }
                return self.start(Trigger::Scheduled);
            }
            Some(false) => {
                self.receive();
                return self.schedule(Duration::from_millis(250));
            }
            Some(true) => {}
        }
        let result = match state.worker.take().unwrap().join() {
            Ok(Outcome::Standard(result)) => *result,
            Ok(Outcome::Maintenance(result, refresh)) => {
                state.events.take();
                return self.finish_maintenance(result, refresh);
            }
            Err(_) => Work {
                sources: None,
                retryable: false,
                check: Some(Err(tr::worker_error().into())),
                library: Err(tr::catalog_error().into()),
                message: String::new(),
            },
        };
        state.events.take();
        let browser = self.browser();
        if let Some(Ok(summary)) = &result.check {
            browser.updates.replace(
                summary
                    .remaining
                    .iter()
                    .filter(|p| p.is_app())
                    .map(|p| (p.name.clone(), p.versions()))
                    .collect(),
            );
        }
        if let Some(sources) = result.sources {
            state.dashboard.borrow_mut().sources = sources;
        }
        match result.library {
            Ok(data) => {
                state.dashboard.borrow_mut().sources.exclude_managed(&data);
                browser.inventory.borrow_mut().invalidate();
                browser.shelf.borrow_mut().reconcile(&data);
                browser.library.replace(data);
                browser.update(false, &result.message);
            }
            Err(error) => browser.update(false, &error),
        }
        let fresh = result.check.is_some();
        let mut retry = state.retries.get() > 0;
        if let Some(check) = result.check {
            let waiting = check.as_ref().is_ok_and(|s| s.deferred.is_some());
            let preview = state.preview.replace(false);
            let backoff = if !preview && result.retryable {
                crate::policy::backoff(state.retries.get())
            } else {
                None
            };
            let deadline = if preview {
                state.next.get()
            } else if let Some(delay) = backoff {
                retry = true;
                state.retries.set(state.retries.get() + 1);
                SystemTime::now() + delay
            } else {
                retry = false;
                state.retries.set(0);
                SystemTime::now() + Preferences::load().interval()
            };
            if !preview && !state.verify {
                crate::alerts::finish(&check, retry);
            }
            state.next.set(deadline);
            let keep_waiting = preview
                && state.defer_deadline.get().is_some()
                && check
                    .as_ref()
                    .is_ok_and(|s| s.remaining.iter().any(|p| p.eligible()) && !s.failed);
            state
                .defer_deadline
                .set((waiting || keep_waiting).then_some(deadline));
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
        self.schedule(if state.defer_deadline.get().is_some() {
            CONDITION_RETRY.min(delay)
        } else {
            delay
        });
        if let Some(result) = state.previous.borrow().as_ref() {
            let mut d = state.dashboard.borrow_mut();
            d.finish(result, &state.last_time.borrow());
            if retry {
                let stamp = state
                    .next
                    .get()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                d.subtitle = format!(
                    "{} · {}",
                    tr::retry_time(),
                    crate::progress::date(Some(stamp.to_string().into()))
                );
            }
            if fresh
                && let Ok(summary) = result
                && !summary.updated.is_empty()
            {
                d.history = History {
                    packages: summary.updated.clone(),
                    date: crate::progress::date(None),
                };
                if !state.verify {
                    let _ = d.history.save();
                }
            }
        }
        if state.updater.pending() && state.updater.restart_requested() {
            state.updater.resume(false, false);
        }
        self.draw();
        if fresh
            && state.dashboard.borrow().admin
            && !crate::alerts::quiet()
            && !Preferences::load().paused()
            && Preferences::load().open_terminal
        {
            settings::open_terminal(self.mtm());
        }
        if state.verify {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }
    fn actions(&self, sender: &NSButton) {
        let mtm = self.mtm();
        let busy = self.ivars().worker.borrow().is_some();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let group = |title: &str| {
            let parent = NSMenuItem::new(mtm);
            parent.setTitle(&NSString::from_str(title));
            let submenu = NSMenu::new(mtm);
            submenu.setAutoenablesItems(false);
            parent.setSubmenu(Some(&submenu));
            menu.addItem(&parent);
            submenu
        };
        let add = |target: &NSMenu, text: &str, action: Option<Sel>, enabled: bool| {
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
            target.addItem(&item);
        };

        add(
            &menu,
            tr::dashboard_title(),
            Some(sel!(showDashboard:)),
            true,
        );
        add(&menu, tr::quick_search(), Some(sel!(quickSearch:)), true);
        let apps = group(tr::apps());
        add(&apps, tr::search_apps(), Some(sel!(browseApps:)), true);
        let suggestions = self.browser().library.borrow().suggestions;
        add(
            &apps,
            &tr::adopt_menu(suggestions),
            Some(sel!(suggestions:)),
            true,
        );
        apps.addItem(&NSMenuItem::separatorItem(mtm));
        add(
            &apps,
            tr::backup_title(),
            Some(sel!(backupProfiles:)),
            !busy,
        );
        add(
            &apps,
            tr::rollback_title(),
            Some(sel!(rollbackApps:)),
            !busy,
        );
        add(&apps, tr::migration(), Some(sel!(migratePackages:)), !busy);

        let updates = group(tr::updates_menu());
        add(
            &updates,
            tr::sources_title(),
            Some(sel!(updateSources:)),
            !busy,
        );
        if self.ivars().dashboard.borrow().admin {
            add(
                &updates,
                tr::terminal_menu(),
                Some(sel!(openTerminal:)),
                true,
            );
        }
        let mut choices = Vec::new();
        for r in crate::policy::rules().unwrap_or_default() {
            choices.push((format!("{} · {}", tr::remove_rule(), r.title()), r));
        }
        for (p, _) in &self.ivars().dashboard.borrow().queue {
            if !p.eligible() {
                continue;
            }
            for (skip, label) in [(true, tr::skip_rule()), (false, tr::pin_rule())] {
                let rule = crate::policy::Rule::new(p, skip);
                choices.push((format!("{} · {}", label, rule.title()), rule));
            }
        }
        for u in &self.ivars().dashboard.borrow().sources.updates {
            if u.allowed() {
                for (skip, label) in [(true, tr::skip_rule()), (false, tr::pin_rule())] {
                    choices.push((
                        format!("{} · {} · {}", label, u.name, u.latest),
                        crate::policy::Rule::external(u, skip),
                    ));
                }
            }
        }
        if !choices.is_empty() {
            let parent = NSMenuItem::new(mtm);
            parent.setTitle(&NSString::from_str(tr::rules_menu()));
            parent.setEnabled(!busy);
            let submenu = NSMenu::new(mtm);
            let mut rules = self.ivars().rules.borrow_mut();
            rules.clear();
            for (text, rule) in choices {
                let item = NSMenuItem::new(mtm);
                item.setTitle(&NSString::from_str(&text));
                item.setTag(rules.len() as isize);
                rules.push(rule);
                // SAFETY: The controller owns the menu actions for this session.
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(changeRule:)));
                }
                submenu.addItem(&item);
            }
            parent.setSubmenu(Some(&submenu));
            updates.addItem(&parent);
        }
        updates.addItem(&NSMenuItem::separatorItem(mtm));
        add(
            &updates,
            tr::helper_menu(),
            Some(sel!(manageInstaller:)),
            !busy,
        );

        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add(&menu, tr::sec_title(), Some(sel!(packageSecurity:)), !busy);
        add(&menu, "Smart Clean…", Some(sel!(smartClean:)), !busy);
        let history = group(tr::history_logs_menu());
        add(
            &history,
            tr::activity_title(),
            Some(sel!(showActivity:)),
            true,
        );
        history.addItem(&NSMenuItem::separatorItem(mtm));
        add(
            &history,
            tr::open_log(),
            Some(sel!(openLog:)),
            brew::log_path().exists(),
        );
        if brew::log_path()
            .with_file_name("Brewbit-install.log")
            .exists()
        {
            add(&history, tr::install_log(), Some(sel!(installLog:)), true);
        }
        let updater = &self.ivars().updater;
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add(&menu, tr::settings_menu(), Some(sel!(openSettings:)), !busy);
        let about = group("Brewbit");
        add(
            &about,
            &format!("Brewbit {}", crate::updater::version()),
            None,
            false,
        );
        add(
            &about,
            if updater.pending() {
                tr::restart()
            } else {
                tr::check_self()
            },
            Some(sel!(checkBrewbit:)),
            !busy && updater.can_check(),
        );
        let details = updater.details();
        if !details.is_empty() {
            add(&about, &details, None, false);
        }
        add(&about, tr::changes(), Some(sel!(releaseNotes:)), true);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add(&menu, tr::quit(), Some(sel!(terminate:)), !busy);
        menu.popUpMenuPositioningItem_atLocation_inView(
            None,
            objc2_foundation::NSPoint::new(0., 0.),
            Some(sender),
        );
    }
}

pub fn run(verify: bool, interface_only: bool) {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let obj = Controller::alloc(mtm).set_ivars(State {
        retries: Cell::new(0),
        rules: RefCell::new(vec![]),
        updater: Default::default(),
        retry_scheduled: Cell::new(false),
        panel: Panel::new(mtm),
        dashboard: RefCell::new(Dashboard {
            history: if interface_only {
                History::default()
            } else {
                History::load()
            },
            ..Default::default()
        }),
        preview: Cell::new(false),
        events: RefCell::new(None),
        browser: OnceCell::new(),
        next: Cell::new(SystemTime::now()),
        previous: RefCell::new(None),
        last_time: RefCell::new(String::new()),
        status: NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength),
        overview: RefCell::new(None),
        worker: RefCell::new(None),
        timer: RefCell::new(None),
        verify,
        defer_deadline: Cell::new(None),
    });
    // SAFETY: Initialize NSObject exactly once and use a matching NSTimer selector.
    let controller: Retained<Controller> = unsafe { msg_send![super(obj), init] };
    // SAFETY: The controller owns the popover and accepts one notification argument.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
            &controller,
            sel!(panelWillClose:),
            Some(NSPopoverWillCloseNotification),
            Some(controller.ivars().panel.popover()),
        );
    }
    // SAFETY: The controller outlives the status button and accepts the sender argument.
    app.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*controller)));
    let status = &controller.ivars().status;
    if let Some(button) = status.button(mtm) {
        unsafe {
            button.setTarget(Some(&controller));
            button.setAction(Some(sel!(togglePanel:)));
        }
    }
    let updater = &controller.ivars().updater;
    if !verify {
        crate::dashboard::search(mtm, false);
    }
    if interface_only {
        assert!(crate::dashboard::search(mtm, true));
    }
    let loaded = updater.start(&controller, verify);
    if verify {
        assert!(loaded, "Sparkle failed to load");
        settings::verify_dialog(mtm, updater);
        if interface_only {
            // Validate native controls without scheduling Sparkle, Homebrew or catalog work.
            let state = controller.ivars();
            let package = serde_json::from_str(
                r#"{"name":"demo","installed_versions":["1"],"current_version":"2"}"#,
            )
            .unwrap();
            // Exercise the ready-to-restart badge without starting a live update.
            let reply = block2::RcBlock::new(|_: isize| panic!("Unexpected restart in UI check"));
            updater.stage(&reply);
            assert!(updater.has_update() && updater.pending());
            let mut d = state.dashboard.borrow_mut();
            d.title = tr::pending(1);
            d.subtitle = tr::waiting_idle().into();
            d.queue.push((package, crate::progress::Stage::Waiting));
            let browser = controller.browser();
            browser.verify_inventory();
            cleanup_ui::verify(mtm);
            crate::backup_ui::verify(mtm);
            crate::rollback_ui::verify(mtm);
            crate::dashboard::show(
                mtm,
                serde_json::json!({
                    "summary":{"at":1700000000,"days":{}},
                    "changes":[], "guards":[], "agents":[], "login":false
                })
                .to_string(),
            )
            .expect("Embedded dashboard rendering failed");
            crate::security_ui::verify(mtm);
            state.panel.render(&controller, &d, browser, updater);
            assert!(state.panel.popover().contentSize().height > 0.);
            println!(
                "{} · {} · {}",
                tr::settings_title(),
                tr::sources_title(),
                d.title
            );
            return;
        }
    }
    controller.start(if verify {
        Trigger::Verify
    } else {
        Trigger::Scheduled
    });
    if std::env::args().any(|a| a == "--browser") {
        controller.browser().show(false, mtm);
    }
    if std::env::args().any(|a| a == "--panel") {
        controller.toggle_panel();
    }
    app.run();
}

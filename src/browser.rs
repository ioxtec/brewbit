use crate::catalog::{App, Library, Status};
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSBackingStoreType, NSButton, NSColor,
    NSFont, NSImageView, NSSearchField, NSSegmentedControl, NSTextField, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString, NSTimer, ns_string};
use std::cell::{Cell, RefCell};

const ROWS: usize = 6;
struct Row {
    image: Retained<NSImageView>,
    name: Retained<NSTextField>,
    desc: Retained<NSTextField>,
    info: Retained<NSTextField>,
    action: Retained<NSButton>,
}

pub struct Browser {
    icons: RefCell<crate::icons::CatalogIcons>,
    icon_timer: RefCell<Option<Retained<NSTimer>>>,
    window: Retained<NSWindow>,
    tabs: Retained<NSSegmentedControl>,
    search: Retained<NSSearchField>,
    message: Retained<NSTextField>,
    counter: Retained<NSTextField>,
    rows: Vec<Row>,
    previous: Retained<NSButton>,
    next: Retained<NSButton>,
    refresh: Retained<NSButton>,
    page: Cell<usize>,
    pub library: RefCell<Library>,
    busy: Cell<bool>,
}

fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

impl Browser {
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> Self {
        // SAFETY: This window is owned by the menu controller and reused after closing.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame(0., 0., 686., 590.),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            window.setReleasedWhenClosed(false);
        }
        window.setTitle(ns_string!("Brewbit · Aplikacje"));
        window.center();
        let view = window.contentView().unwrap();
        let label = |rect: NSRect, bold: bool, size: f64| {
            let field = NSTextField::labelWithString(ns_string!(""), mtm);
            field.setFrame(rect);
            field.setMaximumNumberOfLines(1);
            let font = if bold {
                NSFont::boldSystemFontOfSize(size)
            } else {
                NSFont::systemFontOfSize(size)
            };
            field.setFont(Some(&font));
            view.addSubview(&field);
            field
        };
        let button = |title: &str, rect: NSRect, action: Sel| {
            // SAFETY: Each selector is implemented by the long-lived controller.
            let btn = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(target),
                    Some(action),
                    mtm,
                )
            };
            btn.setFrame(rect);
            view.addSubview(&btn);
            btn
        };
        let tabs = NSSegmentedControl::initWithFrame(
            NSSegmentedControl::alloc(mtm),
            frame(20., 544., 500., 30.),
        );
        tabs.setSegmentCount(3);
        for (i, text) in ["Katalog", "Zainstalowane", "Do przejęcia"]
            .iter()
            .enumerate()
        {
            tabs.setLabel_forSegment(&NSString::from_str(text), i as isize);
            tabs.setWidth_forSegment(153., i as isize);
        }
        tabs.setSelectedSegment(0);
        let search =
            NSSearchField::initWithFrame(NSSearchField::alloc(mtm), frame(24., 502., 638., 29.));
        search.setPlaceholderString(Some(ns_string!("Szukaj po nazwie aplikacji lub pakietu…")));
        search.setSendsSearchStringImmediately(true);
        unsafe {
            tabs.setTarget(Some(target));
            tabs.setAction(Some(sel!(filterApps:)));
            search.setTarget(Some(target));
            search.setAction(Some(sel!(filterApps:)));
        }
        view.addSubview(&tabs);
        view.addSubview(&search);
        let refresh = button("Odśwież", frame(551., 544., 116., 30.), sel!(refreshApps:));
        let message = label(frame(25., 469., 644., 22.), false, 12.);
        message.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let mut rows = Vec::new();
        for index in 0..ROWS {
            let y = 403. - index as f64 * 70.;
            let image = crate::icons::view(&view, frame(21., y + 4., 48., 48.));
            let name = label(frame(78., y + 35., 423., 21.), true, 14.);
            let desc = label(frame(78., y + 16., 423., 18.), false, 12.);
            let info = label(frame(78., y - 1., 423., 17.), false, 11.);
            info.setTextColor(Some(&NSColor::secondaryLabelColor()));
            let action = button("", frame(514., y + 11., 154., 31.), sel!(installApp:));
            rows.push(Row {
                image,
                name,
                desc,
                info,
                action,
            });
        }
        let counter = label(frame(25., 14., 390., 23.), false, 12.);
        let previous = button("‹  Wstecz", frame(441., 12., 106., 30.), sel!(changePage:));
        previous.setTag(-1);
        let next = button("Dalej  ›", frame(551., 12., 116., 30.), sel!(changePage:));
        next.setTag(1);
        Self {
            icons: Default::default(),
            icon_timer: Default::default(),
            window,
            tabs,
            search,
            rows,
            message,
            counter,
            previous,
            next,
            refresh,
            page: Cell::new(0),
            library: RefCell::new(Library::default()),
            busy: Cell::new(true),
        }
    }

    pub fn show(&self, suggestions: bool, mtm: MainThreadMarker) {
        self.tabs
            .setSelectedSegment(if suggestions { 2 } else { 0 });
        self.search.setStringValue(ns_string!(""));
        NSApplication::sharedApplication(mtm).activate();
        self.window.makeKeyAndOrderFront(None);
        self.window.makeFirstResponder(Some(&self.search));
        self.filter();
    }

    pub fn filter(&self) {
        self.page.set(0);
        if !self.busy.get() {
            self.hint();
        }
        self.draw();
    }

    pub fn page(&self, delta: isize) {
        self.page.set(self.page.get().saturating_add_signed(delta));
        self.draw();
    }

    pub fn select(&self, tag: isize, mtm: MainThreadMarker) -> Option<App> {
        if self.busy.get() {
            return None;
        }
        let app = self.library.borrow().apps.get(tag as usize)?.clone();
        let alert = NSAlert::new(mtm);
        let adopt = app.status == Status::Adopt;
        let action = if adopt { "Przejmij" } else { "Zainstaluj" };
        let detail = if adopt {
            "Homebrew przejmie istniejącą aplikację, jeśli jest zgodna z pakietem. Brewbit nie wymusza podmiany plików."
        } else {
            "Homebrew zainstaluje aplikację wraz z zależnościami. Jeśli instalator wymaga hasła, otworzy się Terminal."
        };
        alert.setMessageText(&NSString::from_str(&format!("{action} · {}", app.name)));
        alert.setInformativeText(&NSString::from_str(&format!(
            "{} · {}\n{}\n\n{}\n\n{}",
            app.token, app.version, app.homepage, app.desc, detail
        )));
        alert.addButtonWithTitle(&NSString::from_str(action));
        alert.addButtonWithTitle(ns_string!("Anuluj"));
        (alert.runModal() == NSAlertFirstButtonReturn).then_some(app)
    }

    fn hint(&self) {
        let s = match self.tabs.selectedSegment() {
            1 => "Aplikacje wykryte przez Homebrew. Przy nazwie pakietu widzisz wersję z katalogu.",
            2 => "Możliwe dopasowania spoza Homebrew. Przejęcie wymaga zgodności plików.",
            _ => "Przeszukuj oficjalny katalog aplikacji Homebrew.",
        };
        self.message.setStringValue(&NSString::from_str(s));
        self.message.setToolTip(Some(&self.message.stringValue()));
    }

    pub fn update(&self, busy: bool, message: &str) {
        self.busy.set(busy);
        if message.is_empty() {
            self.hint();
        } else {
            self.message.setStringValue(&NSString::from_str(message));
        }
        self.message.setToolTip(Some(&self.message.stringValue()));
        self.draw();
    }

    fn draw(&self) {
        let lib = self.library.borrow();
        self.tabs.setLabel_forSegment(
            &NSString::from_str(&format!("Zainstalowane ({})", lib.installed)),
            1,
        );
        self.tabs.setLabel_forSegment(
            &NSString::from_str(&format!("Do przejęcia ({})", lib.suggestions)),
            2,
        );
        let filter = match self.tabs.selectedSegment() {
            1 => Some(Status::Installed),
            2 => Some(Status::Adopt),
            _ => None,
        };
        let ids = lib.results(&self.search.stringValue().to_string(), filter);
        let page = self.page.get().min(ids.len().saturating_sub(1) / ROWS);
        self.page.set(page);
        let offset = page * ROWS;
        self.previous.setEnabled(page > 0);
        self.next.setEnabled(offset + ROWS < ids.len());
        self.refresh.setEnabled(!self.busy.get());
        let count = if ids.is_empty() {
            "Brak wyników".into()
        } else {
            format!(
                "{}–{} z {}",
                offset + 1,
                (offset + ROWS).min(ids.len()),
                ids.len()
            )
        };
        self.counter.setStringValue(&NSString::from_str(&count));
        for (i, row) in self.rows.iter().enumerate() {
            let id = ids.get(offset + i);
            row.image.setHidden(id.is_none());
            row.name.setHidden(id.is_none());
            row.desc.setHidden(id.is_none());
            row.info.setHidden(id.is_none());
            row.action.setHidden(id.is_none());
            let Some(&id) = id else { continue };
            let app = &lib.apps[id];
            row.name.setStringValue(&NSString::from_str(&app.name));
            row.desc.setStringValue(&NSString::from_str(&app.desc));
            row.desc.setToolTip(Some(&row.desc.stringValue()));
            row.info.setStringValue(&NSString::from_str(&format!(
                "{}   ·   {}   ·   {}",
                app.token, app.version, app.homepage
            )));
            row.info.setToolTip(Some(&row.info.stringValue()));
            row.action.setTag(id as isize);
            row.action.setTitle(&NSString::from_str(match app.status {
                Status::Available => "Zainstaluj…",
                Status::Installed => "W Homebrew",
                Status::Adopt => "Przejmij…",
                Status::Local => "Na Macu",
            }));
            row.action.setEnabled(
                !self.busy.get() && matches!(app.status, Status::Available | Status::Adopt),
            );
        }
        self.draw_icons(false);
    }

    pub fn load_icons(&self) {
        self.draw_icons(true);
    }

    fn draw_icons(&self, fetch: bool) {
        if let Some(timer) = self.icon_timer.take() {
            timer.invalidate();
        }
        let mut icons = self.icons.borrow_mut();
        icons.collect();
        if !self.window.isVisible() {
            return;
        }
        let lib = self.library.borrow();
        let online = crate::icons::enabled();
        let mut waiting = false;
        for row in &self.rows {
            if !row.image.isHidden()
                && let Some(app) = lib.apps.get(row.action.tag() as usize)
            {
                waiting |= icons.display(&row.image, app, online, fetch);
            }
        }
        if waiting && let Some(target) = self.search.target() {
            // Debounce live typing. Poll only while visible rows need artwork.
            let timer = unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    if fetch { 0.15 } else { 0.35 },
                    &target,
                    sel!(loadIcons:),
                    None,
                    false,
                )
            };
            self.icon_timer.replace(Some(timer));
        }
    }
}

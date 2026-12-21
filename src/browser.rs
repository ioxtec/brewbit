use crate::catalog::{App, Library, Status};
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSApplication, NSBackingStoreType,
    NSButton, NSColor, NSFont, NSImageView, NSScrollView, NSSearchField, NSSegmentedControl,
    NSTextField, NSView, NSViewBoundsDidChangeNotification, NSWindow, NSWindowStyleMask,
    NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSNotificationCenter, NSPoint, NSRect, NSSize, NSString, NSTimer, NSURL,
    ns_string,
};
use std::cell::{Cell, RefCell};

const ROW_HEIGHT: f64 = 70.;
const VISIBLE: usize = 6;
const HEIGHT: f64 = ROW_HEIGHT * VISIBLE as f64;

fn visible_range(count: usize, top: f64) -> std::ops::Range<usize> {
    let top = top.clamp(0., count.saturating_sub(VISIBLE) as f64 * ROW_HEIGHT);
    let first = (top / ROW_HEIGHT).floor() as usize;
    let end = ((top + HEIGHT) / ROW_HEIGHT).ceil() as usize;
    first..end.min(count)
}

fn homepage(value: &str) -> Option<Retained<NSURL>> {
    let url = NSURL::URLWithString(&NSString::from_str(value))?;
    let scheme = url.scheme()?.to_string().to_ascii_lowercase();
    (matches!(scheme.as_str(), "https" | "http")
        && !url.host()?.is_empty()
        && url.user().is_none()
        && url.password().is_none())
    .then_some(url)
}

fn bundle(path: &std::path::Path) -> Option<Retained<NSURL>> {
    if !path.is_absolute()
        || path.extension()? != "app"
        || !path.join("Contents/Info.plist").is_file()
    {
        return None;
    }
    Some(NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?)))
}

struct Row {
    container: Retained<NSView>,
    image: Retained<NSImageView>,
    name: Retained<NSTextField>,
    desc: Retained<NSTextField>,
    info: Retained<NSTextField>,
    home: Retained<NSButton>,
    launch: Retained<NSButton>,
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
    scroll: Retained<NSScrollView>,
    document: Retained<NSView>,
    results: RefCell<Vec<usize>>,
    visible: Cell<(usize, usize)>,
    resizing: Cell<bool>,
    refresh: Retained<NSButton>,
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
        let label = |parent: &NSView, rect: NSRect, bold: bool, size: f64| {
            let field = NSTextField::labelWithString(ns_string!(""), mtm);
            field.setFrame(rect);
            field.setMaximumNumberOfLines(1);
            let font = if bold {
                NSFont::boldSystemFontOfSize(size)
            } else {
                NSFont::systemFontOfSize(size)
            };
            field.setFont(Some(&font));
            parent.addSubview(&field);
            field.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            field
        };
        let button = |parent: &NSView, title: &str, rect: NSRect, action: Sel| {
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
            parent.addSubview(&btn);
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
        let refresh = button(
            &view,
            "Odśwież",
            frame(551., 544., 116., 30.),
            sel!(refreshApps:),
        );
        let message = label(&view, frame(25., 469., 644., 22.), false, 12.);
        message.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let scroll =
            NSScrollView::initWithFrame(NSScrollView::alloc(mtm), frame(0., 44., 686., HEIGHT));
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setVerticalLineScroll(ROW_HEIGHT);
        let document = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 668., HEIGHT));
        scroll.setDocumentView(Some(&document));
        view.addSubview(&scroll);
        let clip = scroll.contentView();
        clip.setPostsBoundsChangedNotifications(true);
        // SAFETY: The controller owns this browser and receives one notification argument.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                target,
                sel!(browserScrolled:),
                Some(NSViewBoundsDidChangeNotification),
                Some(&clip),
            );
        }
        let mut rows = Vec::new();
        // One extra row covers partial items at both edges during smooth scrolling.
        for _ in 0..=VISIBLE {
            let container =
                NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 668., ROW_HEIGHT));
            container.setHidden(true);
            document.addSubview(&container);
            let image = crate::icons::view(&container, frame(21., 11., 48., 48.));
            let name = label(&container, frame(78., 42., 378., 21.), true, 14.);
            let desc = label(&container, frame(78., 23., 378., 18.), false, 12.);
            let info = label(&container, frame(78., 6., 378., 17.), false, 11.);
            info.setTextColor(Some(&NSColor::secondaryLabelColor()));
            let home = crate::icons::icon_button(
                &container,
                target,
                frame(461., 20., 30., 30.),
                "house",
                "Strona internetowa",
                sel!(visitWebsite:),
            );
            let launch = crate::icons::icon_button(
                &container,
                target,
                frame(495., 20., 30., 30.),
                "play.circle",
                "Otwórz aplikację",
                sel!(launchApp:),
            );
            let action = button(
                &container,
                "",
                frame(529., 18., 135., 31.),
                sel!(installApp:),
            );
            rows.push(Row {
                container,
                image,
                name,
                desc,
                info,
                home,
                launch,
                action,
            });
        }
        let counter = label(&view, frame(25., 11., 630., 23.), false, 12.);
        counter.setTextColor(Some(&NSColor::secondaryLabelColor()));
        Self {
            icons: Default::default(),
            icon_timer: Default::default(),
            window,
            tabs,
            search,
            rows,
            message,
            counter,
            scroll,
            document,
            refresh,
            results: Default::default(),
            visible: Cell::new((0, 0)),
            resizing: Cell::new(false),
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
        if !self.busy.get() {
            self.hint();
        }
        self.draw(true);
    }

    pub fn visit_website(&self, tag: isize) {
        let url = self
            .library
            .borrow()
            .apps
            .get(tag as usize)
            .and_then(|app| homepage(&app.homepage));
        self.open(url, "Nie udało się otworzyć strony internetowej.");
    }

    pub fn launch(&self, tag: isize) {
        let url = self
            .library
            .borrow()
            .apps
            .get(tag as usize)
            .and_then(|app| app.local_path.as_deref())
            .and_then(bundle);
        self.open(url, "Nie udało się otworzyć aplikacji. Odśwież katalog.");
    }

    fn open(&self, url: Option<Retained<NSURL>>, error: &str) {
        if !url.is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url)) {
            let text = NSString::from_str(error);
            self.message.setStringValue(&text);
            self.message.setToolTip(Some(&text));
        }
    }

    pub fn select(&self, tag: isize, mtm: MainThreadMarker) -> Option<App> {
        if self.busy.get() {
            return None;
        }
        let app = self.library.borrow().apps.get(tag as usize)?.clone();
        let alert = NSAlert::new(mtm);
        if let Some(icon) = self
            .rows
            .iter()
            .find(|row| !row.container.isHidden() && row.action.tag() == tag)
            .and_then(|row| row.image.image())
        {
            // SAFETY: The selected row supplied a non-null NSImage.
            unsafe { alert.setIcon(Some(&icon)) };
        }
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
        self.draw(false);
    }

    fn draw(&self, reset: bool) {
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
        let top = if reset { 0. } else { self.top() };
        let height = ids.len().max(VISIBLE) as f64 * ROW_HEIGHT;
        self.results.replace(ids);
        self.refresh.setEnabled(!self.busy.get());
        // AppKit posts bounds notifications synchronously during document resizing.
        self.resizing.set(true);
        self.document.setFrameSize(NSSize::new(668., height));
        self.document
            .scrollPoint(NSPoint::new(0., (height - HEIGHT - top).max(0.)));
        self.resizing.set(false);
        self.render_rows(true);
    }

    fn top(&self) -> f64 {
        // An unflipped NSView measures upwards from the bottom.
        let bounds = self.scroll.contentView().bounds();
        (self.document.frame().size.height - bounds.origin.y - bounds.size.height).max(0.)
    }

    pub fn scrolled(&self) {
        if !self.resizing.get() {
            self.render_rows(false);
        }
    }

    fn render_rows(&self, force: bool) {
        let ids = self.results.borrow();
        let range = visible_range(ids.len(), self.top());
        if self.visible.replace((range.start, range.end)) == (range.start, range.end) && !force {
            return;
        }
        let count = if ids.is_empty() {
            "Brak wyników".into()
        } else {
            format!("{}–{} z {}", range.start + 1, range.end, ids.len())
        };
        self.counter.setStringValue(&NSString::from_str(&count));
        let lib = self.library.borrow();
        let height = self.document.frame().size.height;
        for (i, row) in self.rows.iter().enumerate() {
            let position = range.start + i;
            row.container.setHidden(position >= range.end);
            if position >= range.end {
                continue;
            }
            row.container.setFrameOrigin(NSPoint::new(
                0.,
                height - (position + 1) as f64 * ROW_HEIGHT,
            ));
            let id = ids[position];
            let app = &lib.apps[id];
            row.name.setStringValue(&NSString::from_str(&app.name));
            row.desc.setStringValue(&NSString::from_str(&app.desc));
            row.desc.setToolTip(Some(&row.desc.stringValue()));
            row.info.setStringValue(&NSString::from_str(&format!(
                "{}   ·   {}   ·   {}",
                app.token, app.version, app.homepage
            )));
            row.info.setToolTip(Some(&row.info.stringValue()));
            let site = homepage(&app.homepage);
            row.home.setHidden(site.is_none());
            row.home.setTag(id as isize);
            row.home
                .setToolTip(Some(&NSString::from_str(&app.homepage)));
            row.home
                .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                    "Strona internetowa · {}",
                    app.name
                ))));
            row.launch.setHidden(app.local_path.is_none());
            row.launch.setTag(id as isize);
            let launch = NSString::from_str(&format!("Otwórz {}", app.name));
            row.launch.setToolTip(Some(&launch));
            row.launch.setAccessibilityLabel(Some(&launch));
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

    pub fn artwork(&self, token: &str, cask: bool) -> Option<Retained<objc2_app_kit::NSImage>> {
        if !cask {
            return crate::tool_icons::image(token);
        }
        self.library
            .borrow()
            .apps
            .iter()
            .find(|app| app.token == token)
            .and_then(crate::icons::local)
            .or_else(|| self.icons.borrow().cached(token))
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
            if !row.container.isHidden()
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_open_web_links() {
        assert!(homepage("https://example.org/product?lang=pl").is_some());
        assert!(homepage("http://example.org").is_some());
        for url in [
            "",
            "file:///tmp/test",
            "mailto:test@example.org",
            "https:///page",
            "https://user@example.com",
            "example.org",
        ] {
            assert!(homepage(url).is_none(), "{url}");
        }
    }

    #[test]
    fn launch_requires_a_local_app_bundle() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("Example.app");
        assert!(bundle(&app).is_none());
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), "test").unwrap();
        assert!(bundle(&app).unwrap().isFileURL());
        assert!(bundle(root.path()).is_none());
    }

    #[test]
    fn virtual_rows_cover_partial_scroll_and_bounce() {
        assert_eq!(visible_range(0, 0.), 0..0);
        assert_eq!(visible_range(3, 200.), 0..3);
        assert_eq!(visible_range(52, -80.), 0..6);
        assert_eq!(visible_range(52, 0.5), 0..7);
        assert_eq!(visible_range(52, 70.), 1..7);
        assert_eq!(visible_range(52, 4000.), 46..52);
        for offset in 0..=7000 {
            let range = visible_range(100, offset as f64);
            assert!(range.len() <= VISIBLE + 1 && range.end <= 100);
        }
    }
}

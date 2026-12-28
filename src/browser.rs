use crate::catalog::{App, Library, Status};
use crate::i18n as tr;
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSApplication, NSBackingStoreType, NSBox,
    NSBoxType, NSButton, NSColor, NSFont, NSImageView, NSScrollView, NSSearchField,
    NSTextAlignment, NSTextField, NSView, NSViewBoundsDidChangeNotification, NSWindow,
    NSWindowStyleMask, NSWorkspace,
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
    favorite: Retained<NSButton>,
    queue: Retained<NSButton>,
    details: Retained<NSButton>,
    home: Retained<NSButton>,
    launch: Retained<NSButton>,
    action: Retained<NSButton>,
}

pub struct Browser {
    pub shelf: RefCell<crate::storefront::Shelf>,
    collection: Retained<objc2_app_kit::NSPopUpButton>,
    checkout: Retained<NSButton>,
    pub inventory: RefCell<crate::inventory::Inventory>,
    inventory_controls: Vec<Retained<NSButton>>,
    icons: RefCell<crate::icons::CatalogIcons>,
    icon_timer: RefCell<Option<Retained<NSTimer>>>,
    window: Retained<NSWindow>,
    section: Cell<usize>,
    sidebar: Vec<Retained<NSButton>>,
    marker: Retained<NSBox>,
    heading: Retained<NSTextField>,
    ranks: RefCell<crate::discovery::Ranks>,
    ranking: RefCell<Option<std::thread::JoinHandle<Option<crate::discovery::Ranks>>>>,
    pub updates: RefCell<std::collections::HashMap<String, String>>,
    pub details: crate::app_details::Details,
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
    clean: Retained<NSButton>,
    pub library: RefCell<Library>,
    busy: Cell<bool>,
}

pub(super) fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

impl Browser {
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> Self {
        // SAFETY: This window is owned by the menu controller and reused after closing.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame(0., 0., 890., 590.),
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
        window.setTitle(&NSString::from_str(tr::apps_title()));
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
        let side = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 204., 590.));
        // Resolve the new AppKit class at runtime to keep macOS 14 and 15 supported.
        if objc2::runtime::AnyClass::get(c"NSGlassEffectView").is_some() {
            use objc2_app_kit::NSGlassEffectView;
            let glass = NSGlassEffectView::initWithFrame(
                NSGlassEffectView::alloc(mtm),
                frame(5., 5., 199., 580.),
            );
            glass.setCornerRadius(18.);
            glass.setContentView(Some(&side));
            view.addSubview(&glass);
        } else {
            use objc2_app_kit::{NSVisualEffectMaterial, NSVisualEffectView};
            let material =
                NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), side.frame());
            material.setMaterial(NSVisualEffectMaterial::Sidebar);
            material.addSubview(&side);
            view.addSubview(&material);
        }
        let body = NSView::initWithFrame(NSView::alloc(mtm), frame(204., 0., 686., 590.));
        view.addSubview(&body);
        let view = body;
        let marker = NSBox::initWithFrame(NSBox::alloc(mtm), frame(10., 0., 184., 32.));
        marker.setBoxType(NSBoxType::Custom);
        marker.setBorderWidth(0.);
        marker.setCornerRadius(8.);
        marker.setFillColor(&NSColor::controlAccentColor().colorWithAlphaComponent(0.16));
        side.addSubview(&marker);
        for (text, y) in [(tr::catalog(), 548.), (tr::categories(), 291.)] {
            let field = label(&side, frame(19., y, 165., 20.), true, 12.);
            field.setStringValue(&NSString::from_str(text));
            field.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        let sidebar = crate::discovery::sections()
            .into_iter()
            .enumerate()
            .map(|(i, (text, symbol))| {
                let y = if i < 6 {
                    510. - i as f64 * 36.
                } else {
                    253. - (i - 6) as f64 * 36.
                };
                let btn = button(
                    &side,
                    &format!("  {text}"),
                    frame(18., y, 174., 32.),
                    sel!(changeSection:),
                );
                btn.setBordered(false);
                btn.setAlignment(NSTextAlignment::Left);
                btn.setTag(i as isize);
                btn.setImage(
                    objc2_app_kit::NSImage::imageWithSystemSymbolName_accessibilityDescription(
                        &NSString::from_str(symbol),
                        None,
                    )
                    .as_deref(),
                );
                btn.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeft);
                btn
            })
            .collect();
        let heading = label(&view, frame(24., 543., 380., 32.), true, 21.);
        let search =
            NSSearchField::initWithFrame(NSSearchField::alloc(mtm), frame(24., 502., 638., 29.));
        search.setAccessibilityLabel(Some(&NSString::from_str(tr::search_hint())));
        search.setPlaceholderString(Some(&NSString::from_str(tr::search_hint())));
        search.setSendsSearchStringImmediately(true);
        unsafe {
            search.setTarget(Some(target));
            search.setAction(Some(sel!(filterApps:)));
        }

        view.addSubview(&search);
        use objc2_app_kit::NSPopUpButton;
        let collection = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            frame(444., 502., 221., 29.),
            false,
        );
        for title in crate::storefront::filters() {
            collection.addItemWithTitle(&NSString::from_str(title));
        }
        // SAFETY: The menu controller owns the browser and implements filterApps:.
        unsafe {
            collection.setTarget(Some(target));
            collection.setAction(Some(sel!(filterApps:)));
        }
        view.addSubview(&collection);
        let checkout = button(&view, "", frame(433., 7., 232., 30.), sel!(installQueue:));
        checkout.setHidden(true);
        let inventory_controls = (0..4)
            .map(|i| {
                let control = button(
                    &view,
                    "",
                    frame(
                        287. + i as f64 * 92.,
                        502.,
                        if i == 3 { 104. } else { 92. },
                        29.,
                    ),
                    sel!(inventoryOption:),
                );
                control.setTag(i);
                control.setHidden(true);
                if i == 3 {
                    control.setToolTip(Some(&NSString::from_str(tr::inventory_filter())));
                }
                control
            })
            .collect();
        let clean = button(
            &view,
            "Smart Clean…",
            frame(413., 544., 136., 30.),
            sel!(smartClean:),
        );
        let refresh = button(
            &view,
            tr::refresh(),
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
            let name = label(&container, frame(78., 42., 344., 21.), true, 14.);
            let desc = label(&container, frame(78., 23., 344., 18.), false, 12.);
            let info = label(&container, frame(78., 6., 344., 17.), false, 11.);
            info.setTextColor(Some(&NSColor::secondaryLabelColor()));
            let favorite = crate::icons::icon_button(
                &container,
                target,
                frame(393., 20., 30., 30.),
                "heart",
                tr::add_saved(),
                sel!(favoriteApp:),
            );
            let queue = crate::icons::icon_button(
                &container,
                target,
                frame(495., 20., 30., 30.),
                "plus.circle",
                tr::add_queue(),
                sel!(queueApp:),
            );
            let details = crate::icons::icon_button(
                &container,
                target,
                frame(427., 20., 30., 30.),
                "info.circle",
                tr::app_info(),
                sel!(showDetails:),
            );
            let home = crate::icons::icon_button(
                &container,
                target,
                frame(461., 20., 30., 30.),
                "house",
                tr::website(),
                sel!(visitWebsite:),
            );
            let launch = crate::icons::icon_button(
                &container,
                target,
                frame(495., 20., 30., 30.),
                "play.circle",
                tr::open_app(),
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
                favorite,
                queue,
                details,
                home,
                launch,
                action,
            });
        }
        let counter = label(&view, frame(25., 11., 397., 23.), false, 12.);
        counter.setTextColor(Some(&NSColor::secondaryLabelColor()));
        Self {
            shelf: RefCell::new(crate::storefront::Shelf::load()),
            collection,
            checkout,
            inventory: Default::default(),
            inventory_controls,
            icons: Default::default(),
            icon_timer: Default::default(),
            window,
            section: Cell::new(0),
            marker,
            sidebar,
            heading,
            ranks: Default::default(),
            ranking: Default::default(),
            updates: Default::default(),
            details: crate::app_details::Details::new(&view, target),
            search,
            rows,
            message,
            counter,
            scroll,
            document,
            refresh,
            clean,
            results: Default::default(),
            visible: Cell::new((0, 0)),
            resizing: Cell::new(false),
            library: RefCell::new(Library::default()),
            busy: Cell::new(true),
        }
    }

    pub fn show(&self, suggestions: bool, mtm: MainThreadMarker) {
        self.section.set(if suggestions { 5 } else { 0 });
        self.search.setStringValue(ns_string!(""));
        NSApplication::sharedApplication(mtm).activate();
        self.window.makeKeyAndOrderFront(None);
        self.window.makeFirstResponder(Some(&self.search));
        self.filter();
    }

    pub fn set_query(&self, query: &NSString) {
        // Search the full catalog even if the previous visit was filtered to favorites.
        self.collection.selectItemAtIndex(0);
        self.search.setStringValue(query);
        self.filter();
    }

    pub fn toggle_pick(&self, tag: isize, favorite: bool) {
        {
            let lib = self.library.borrow();
            let Some(app) = lib.apps.get(tag as usize) else {
                return;
            };
            if app.status == Status::Standalone {
                return;
            }
            if favorite {
                self.shelf.borrow_mut().favorite(&app.token);
            } else if !self.busy.get() {
                self.shelf.borrow_mut().toggle(app);
            }
        }
        self.draw(false);
    }
    pub fn confirm_queue(&self, mtm: MainThreadMarker) -> Option<Vec<App>> {
        if self.busy.get() {
            return None;
        }
        let apps: Vec<App> = {
            let lib = self.library.borrow();
            self.shelf
                .borrow()
                .queue
                .iter()
                .map(|t| {
                    lib.apps
                        .iter()
                        .find(|a| a.status == Status::Available && &a.token == t)
                        .cloned()
                })
                .collect::<Option<_>>()?
        };
        if apps.is_empty() {
            return None;
        }
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(tr::install_queue()));
        alert.setInformativeText(&NSString::from_str(tr::queue_hint()));
        let rows: Vec<_> = apps
            .iter()
            .map(|a| format!("{} · {} · {}", a.name, a.version, a.token))
            .collect();
        alert.setAccessoryView(Some(&crate::cleanup_ui::list(mtm, &rows)));
        alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
        alert.addButtonWithTitle(&NSString::from_str(tr::install()));
        (alert.runModal() == NSAlertFirstButtonReturn + 1).then_some(apps)
    }

    pub fn refresh_ranking(&self) {
        if self.section.get() == 1 && self.ranking.borrow().is_none() {
            self.ranking
                .replace(Some(std::thread::spawn(crate::discovery::popular)));
        }
    }
    pub fn verify_inventory(&self) {
        self.section.set(3);
        self.filter();
        for tag in [1, 2, 0, 3, 3, 3, 3] {
            self.inventory_option(tag);
        }
        assert_eq!(self.inventory.borrow().threshold, 0);
        assert!(self.inventory_controls.iter().all(|c| !c.isHidden()));
        self.section.set(0);
        self.filter();
        assert!(self.inventory_controls.iter().all(|c| c.isHidden()));
        assert_eq!(
            self.collection.numberOfItems() as usize,
            crate::storefront::filters().len()
        );
        let index=serde_json::from_str(r#"{"metadata":{"generated_at":1},"casks":{"krita":{"names":["Krita"],"version":"1.0","tap_string":"homebrew/cask","raw_artifacts":[[":app",["Krita.app"]]]}}}"#).unwrap();
        self.library
            .replace(crate::catalog::build(index, Default::default(), &[]));
        self.busy.set(false);
        self.collection.selectItemAtIndex(2);
        self.set_query(ns_string!("Photoshop"));
        assert_eq!(self.collection.indexOfSelectedItem(), 0);
        assert_eq!(self.results.borrow().len(), 1);
        self.toggle_pick(0, false);
        assert!(!self.checkout.isHidden());
        self.collection.selectItemAtIndex(2);
        self.search.setStringValue(ns_string!(""));
        self.filter();
        assert_eq!(self.results.borrow().len(), 1);
        self.toggle_pick(0, false);
        assert!(self.checkout.isHidden() && self.results.borrow().is_empty());
        self.collection.selectItemAtIndex(0);
        self.library.replace(Default::default());
        self.filter();
    }

    pub fn inventory_option(&self, tag: usize) {
        let mut inventory = self.inventory.borrow_mut();
        match tag {
            0..=2 => inventory.order = tag,
            3 => inventory.threshold = (inventory.threshold + 30) % 120,
            _ => return,
        }
        drop(inventory);
        self.filter();
    }

    fn inventory_controls(&self, enabled: bool) {
        self.search
            .setFrame(frame(24., 502., if enabled { 258. } else { 638. }, 29.));
        let inventory = self.inventory.borrow();
        for (i, control) in self.inventory_controls.iter().enumerate() {
            control.setHidden(!enabled);
            if !enabled {
                continue;
            }
            let title = if i < 3 {
                let name = [
                    tr::inventory_name(),
                    tr::inventory_size(),
                    tr::inventory_usage(),
                ][i];
                let arrow = if inventory.order != i {
                    ""
                } else if i == 0 {
                    " ↑"
                } else {
                    " ↓"
                };
                format!("{name}{arrow}")
            } else if inventory.threshold == 0 {
                tr::inventory_all().to_owned()
            } else {
                format!("{}+", tr::inventory_days(inventory.threshold))
            };
            control.setTitle(&NSString::from_str(&title));
        }
    }

    pub fn section(&self, tag: isize) {
        if tag < 0 || tag as usize >= self.sidebar.len() {
            return;
        }
        self.section.set(tag as usize);
        self.search.setStringValue(ns_string!(""));
        if self.ranks.borrow().is_empty() {
            self.refresh_ranking();
        }
        self.filter();
    }
    pub fn show_details(&self, id: usize) {
        let lib = self.library.borrow();
        let Some(app) = lib.apps.get(id) else { return };
        self.heading
            .setStringValue(&NSString::from_str(tr::app_info()));
        self.checkout.setHidden(true);
        self.scroll.setHidden(true);
        self.counter.setHidden(true);
        self.details.show(app, id, self.busy.get());
        self.draw_icons(false);
    }
    pub fn back(&self) {
        self.heading.setStringValue(&NSString::from_str(
            crate::discovery::sections()[self.section.get()].0,
        ));
        self.details.hide();
        self.checkout
            .setHidden(self.shelf.borrow().queue.is_empty());
        self.scroll.setHidden(false);
        self.counter.setHidden(false);
    }
    pub fn filter(&self) {
        self.back();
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
        self.open(url, tr::website_error());
    }

    pub fn launch(&self, tag: isize) {
        let url = self
            .library
            .borrow()
            .apps
            .get(tag as usize)
            .and_then(|app| app.local_path.as_deref())
            .and_then(bundle);
        let path = url.as_ref().and_then(|url| url.path());
        if !self.open(url, tr::launch_error())
            && let Some(path) = path
        {
            crate::rollback::rejected(path.to_string().into());
        }
    }

    fn open(&self, url: Option<Retained<NSURL>>, error: &str) -> bool {
        if !url.is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url)) {
            let text = NSString::from_str(error);
            self.message.setStringValue(&text);
            self.message.setToolTip(Some(&text));
            return false;
        }
        true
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
        let action = if adopt { tr::adopt() } else { tr::install() };
        let detail = if adopt {
            tr::adopt_hint()
        } else {
            tr::install_hint()
        };
        alert.setMessageText(&NSString::from_str(&format!("{action} · {}", app.name)));
        alert.setInformativeText(&NSString::from_str(&format!(
            "{} · {}\n{}\n\n{}\n\n{}",
            app.token, app.version, app.homepage, app.desc, detail
        )));
        alert.addButtonWithTitle(&NSString::from_str(action));
        alert.addButtonWithTitle(&NSString::from_str(tr::cancel()));
        (alert.runModal() == NSAlertFirstButtonReturn).then_some(app)
    }

    fn hint(&self) {
        let s = match self.section.get() {
            1 if self.ranking.borrow().is_some() => tr::fetching_info(),
            1 if self.ranks.borrow().is_empty() => tr::rank_error(),
            1 => tr::popular_hint(),
            2 => tr::recent_hint(),
            4 => tr::catalog_update_hint(),
            3 => tr::installed_hint(),
            5 => tr::suggestions_hint(),
            _ => tr::catalog_hint(),
        };
        self.message.setStringValue(&NSString::from_str(s));
        self.message.setToolTip(Some(&self.message.stringValue()));
    }

    pub fn progress(&self, message: &str) {
        let text = NSString::from_str(message);
        self.message.setStringValue(&text);
        self.message.setToolTip(Some(&text));
    }

    pub fn update(&self, busy: bool, message: &str) {
        self.back();
        self.busy.set(busy);
        if message.is_empty() {
            self.hint();
        } else {
            self.message.setStringValue(&NSString::from_str(message));
        }
        self.message.setToolTip(Some(&self.message.stringValue()));
        if self.window.isVisible() {
            self.draw(false);
        }
    }

    fn draw(&self, reset: bool) {
        let lib = self.library.borrow();
        let section = self.section.get();
        self.inventory_controls(section == 3);
        self.collection.setHidden(section != 0);
        if section == 0 {
            self.search.setFrame(frame(24., 502., 414., 29.));
        }
        let n = self.shelf.borrow().queue.len();
        self.checkout
            .setTitle(&NSString::from_str(&format!("{} ({n})…", tr::install())));
        self.checkout.setHidden(n == 0 || self.scroll.isHidden());
        self.checkout.setEnabled(!self.busy.get());
        if section == 3 {
            self.inventory.borrow_mut().start(&lib);
            if self.inventory.borrow().pending() && !self.busy.get() {
                self.progress(tr::inventory_loading());
            }
        }
        let sections = crate::discovery::sections();
        for (i, button) in self.sidebar.iter().enumerate() {
            let title = match i {
                3 => tr::installed_count(lib.installed),
                5 => tr::suggestions_count(lib.suggestions),
                4 => format!("{} ({})", tr::pending_apps(), self.updates.borrow().len()),
                _ => sections[i].0.into(),
            };
            button.setTitle(&NSString::from_str(&format!("  {title}")));
            button.setFont(Some(&*if i == section {
                NSFont::boldSystemFontOfSize(13.)
            } else {
                NSFont::systemFontOfSize(13.)
            }));
        }
        self.marker
            .setFrameOrigin(NSPoint::new(10., self.sidebar[section].frame().origin.y));
        self.heading
            .setStringValue(&NSString::from_str(sections[section].0));
        let filter = match section {
            3 => Some(Status::Installed),
            5 => Some(Status::Adopt),
            _ => None,
        };
        let query = self.search.stringValue().to_string();
        let mut ids = lib.results(&query, filter);
        if section == 0 {
            let filter = self.collection.indexOfSelectedItem();
            let query = query.trim().to_lowercase();
            if !query.is_empty() && matches!(filter, 0 | 5) {
                for (id, app) in lib.apps.iter().enumerate() {
                    if app.status != Status::Standalone
                        && crate::storefront::alternative(&app.token)
                            .is_some_and(|p| p.to_lowercase().contains(&query))
                        && !ids.contains(&id)
                    {
                        ids.push(id);
                    }
                }
            }
            let shelf = self.shelf.borrow();
            ids.retain(|&id| shelf.matches(filter, &lib.apps[id].token));
            if filter == 2 {
                ids.sort_by_key(|&id| shelf.queue.iter().position(|t| *t == lib.apps[id].token));
            }
        }
        crate::discovery::narrow(
            &mut ids,
            &lib.apps,
            section,
            &self.ranks.borrow(),
            &lib.recent,
            &self.updates.borrow(),
        );
        if section == 3 {
            self.inventory.borrow().arrange(&mut ids, &lib);
        }
        let top = if reset { 0. } else { self.top() };
        let height = ids.len().max(VISIBLE) as f64 * ROW_HEIGHT;
        self.results.replace(ids);
        self.refresh.setEnabled(!self.busy.get());
        self.clean.setEnabled(!self.busy.get());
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
            tr::empty().into()
        } else {
            tr::range(range.start + 1, range.end, ids.len())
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
            let installed = self.section.get() == 3;
            let shelf = self.shelf.borrow();
            let saved = shelf.favorites.contains(&app.token);
            let queued = shelf.queue.contains(&app.token);
            row.favorite.setHidden(installed);
            row.queue.setHidden(app.status != Status::Available);
            row.queue.setEnabled(!self.busy.get());
            for (button, symbol, hint) in [
                (
                    &row.favorite,
                    if saved { "heart.fill" } else { "heart" },
                    if saved {
                        tr::remove_saved()
                    } else {
                        tr::add_saved()
                    },
                ),
                (
                    &row.queue,
                    if queued {
                        "checkmark.circle.fill"
                    } else {
                        "plus.circle"
                    },
                    if queued {
                        tr::remove_queue()
                    } else {
                        tr::add_queue()
                    },
                ),
            ] {
                button.setTag(id as isize);
                let label = NSString::from_str(&format!("{hint} · {}", app.name));
                button.setToolTip(Some(&label));
                button.setAccessibilityLabel(Some(&label));
                button.setImage(
                    objc2_app_kit::NSImage::imageWithSystemSymbolName_accessibilityDescription(
                        &NSString::from_str(symbol),
                        None,
                    )
                    .as_deref(),
                );
            }
            for field in [&row.name, &row.desc, &row.info] {
                field.setFrameSize(NSSize::new(
                    if installed { 344. } else { 310. },
                    field.frame().size.height,
                ));
            }
            row.name.setStringValue(&NSString::from_str(&app.name));
            row.name.setToolTip(None);
            row.info.setTextColor(Some(&NSColor::secondaryLabelColor()));
            row.desc.setStringValue(&NSString::from_str(&app.desc));
            row.desc.setToolTip(Some(&row.desc.stringValue()));
            row.info.setStringValue(&NSString::from_str(&format!(
                "{}   ·   {}   ·   {}",
                app.token, app.version, app.homepage
            )));
            if self.section.get() == 0
                && let Some(product) = crate::storefront::alternative(&app.token)
            {
                row.info.setStringValue(&NSString::from_str(&format!(
                    "{} · {}",
                    tr::instead_of(product),
                    app.version
                )));
            }
            row.info.setToolTip(Some(&row.info.stringValue()));
            if self.section.get() == 3 {
                let path = app
                    .local_path
                    .as_deref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let text = if app.status == Status::Standalone {
                    format!("{} · {}", app.version, path)
                } else {
                    format!("Homebrew · {} · {}", app.token, app.version)
                };
                if let Some(item) = self.inventory.borrow().get(app.local_path.as_deref()) {
                    let source = if app.status == Status::Installed {
                        "Homebrew"
                    } else {
                        &app.desc
                    };
                    let (flags, stats, dates, unused) = item.lines(source, &app.version);
                    if !flags.is_empty() {
                        row.name.setStringValue(&NSString::from_str(&format!(
                            "{flags} · {}",
                            app.name
                        )));
                    }
                    row.name
                        .setToolTip(Some(&NSString::from_str(&format!("{}\n{path}", app.name))));
                    row.desc.setStringValue(&NSString::from_str(&stats));
                    row.desc
                        .setToolTip(Some(&NSString::from_str(&format!("{stats}\n{path}"))));
                    row.info.setStringValue(&NSString::from_str(&dates));
                    if unused {
                        row.info.setTextColor(Some(&NSColor::systemOrangeColor()));
                    }
                } else {
                    row.info.setStringValue(&NSString::from_str(&text));
                }
                row.info.setToolTip(Some(&row.info.stringValue()));
            }
            let details = NSString::from_str(&format!("{} · {}", tr::app_info(), app.name));
            row.details.setAccessibilityLabel(Some(&details));
            row.details.setToolTip(Some(&details));
            row.details.setTag(id as isize);
            if self.section.get() == 4
                && let Some(version) = self.updates.borrow().get(&app.token)
            {
                row.info.setStringValue(&NSString::from_str(version));
                row.info.setToolTip(Some(&row.info.stringValue()));
            }
            let site = homepage(&app.homepage);
            row.home.setHidden(site.is_none());
            row.home.setTag(id as isize);
            row.home
                .setToolTip(Some(&NSString::from_str(&app.homepage)));
            row.home
                .setAccessibilityLabel(Some(&NSString::from_str(&tr::website_label(&app.name))));
            row.launch.setHidden(app.local_path.is_none());
            row.launch.setTag(id as isize);
            let launch = NSString::from_str(&tr::launch(&app.name));
            row.launch.setToolTip(Some(&launch));
            row.launch.setAccessibilityLabel(Some(&launch));
            row.action.setTag(id as isize);
            let remove = self.section.get() == 3 && crate::uninstall::eligible(app);
            // Recycled buttons must change both their action and title when switching sections.
            unsafe {
                row.action.setAction(Some(if remove {
                    sel!(uninstallApp:)
                } else {
                    sel!(installApp:)
                }));
            }
            row.action.setTitle(&NSString::from_str(match app.status {
                _ if remove => tr::remove_app(),
                Status::Available => tr::install_button(),
                Status::Installed => tr::in_brew(),
                Status::Adopt => tr::adopt_button(),
                Status::Local | Status::Standalone => tr::local(),
            }));
            row.action
                .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                    "{} · {}",
                    row.action.title(),
                    app.name
                ))));
            row.action.setEnabled(
                !self.busy.get()
                    && (remove || matches!(app.status, Status::Available | Status::Adopt)),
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
        let ready = self.inventory.borrow_mut().poll();
        if ready && self.section.get() == 3 && self.window.isVisible() {
            if !self.busy.get() {
                self.hint();
            }
            self.draw(false);
        }
        if self
            .ranking
            .borrow()
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            let job = self.ranking.take().unwrap();
            self.ranks
                .replace(job.join().ok().flatten().unwrap_or_default());
            if self.section.get() == 1 {
                if !self.busy.get() {
                    self.hint();
                }
                self.draw(true);
            }
        }
        self.details.poll();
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
        let mut waiting = self.ranking.borrow().is_some()
            || self.details.pending()
            || self.inventory.borrow().pending();
        if let Some((id, icon)) = self.details.selected_icon()
            && let Some(app) = lib.apps.get(id)
        {
            waiting |= icons.display(icon, app, online, fetch);
        }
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

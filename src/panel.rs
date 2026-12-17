use crate::{
    brew::Package,
    catalog::Library,
    progress::{Dashboard, Stage},
};
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker, NSPoint, NSRect, NSRectEdge, NSSize, NSString, ns_string,
};

const WIDTH: f64 = 380.;
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

fn label(parent: &NSView, r: NSRect, text: &str, size: f64, bold: bool) -> Retained<NSTextField> {
    let field = NSTextField::labelWithString(&NSString::from_str(text), parent.mtm());
    let font = if bold {
        NSFont::boldSystemFontOfSize(size)
    } else {
        NSFont::systemFontOfSize(size)
    };
    field.setFont(Some(&font));
    field.setFrame(r);
    field.setMaximumNumberOfLines(1);
    field.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    field.setToolTip(Some(&field.stringValue()));
    parent.addSubview(&field);
    field
}

fn icon(parent: &NSView, r: NSRect, name: &str, color: &NSColor) {
    let view = NSImageView::initWithFrame(NSImageView::alloc(parent.mtm()), r);
    view.setImage(symbol(name).as_deref());
    view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    view.setContentTintColor(Some(color));
    parent.addSubview(&view);
}

fn button(
    parent: &NSView,
    target: &AnyObject,
    r: NSRect,
    title: &str,
    action: Sel,
) -> Retained<NSButton> {
    // SAFETY: Each selector is a one-argument action on the retained menu controller.
    let b = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            parent.mtm(),
        )
    };
    b.setFrame(r);
    parent.addSubview(&b);
    b
}

fn divider(parent: &NSView, y: f64) {
    let line = NSBox::initWithFrame(NSBox::alloc(parent.mtm()), rect(18., y, WIDTH - 36., 1.));
    line.setBoxType(NSBoxType::Separator);
    parent.addSubview(&line);
}

fn row(parent: &NSView, y: f64, p: &Package, stage: Stage, library: &Library) {
    let (mark, description, color) = match stage {
        Stage::Waiting => ("circle", "Czeka", NSColor::secondaryLabelColor()),
        Stage::Fetching => (
            "arrow.down.circle.fill",
            "Pobieranie",
            NSColor::systemBlueColor(),
        ),
        Stage::Upgrading | Stage::Installing => (
            "arrow.triangle.2.circlepath",
            "W toku",
            NSColor::systemBlueColor(),
        ),
        Stage::Processed => (
            "checkmark.circle",
            "Weryfikacja",
            NSColor::secondaryLabelColor(),
        ),
        Stage::Failed => (
            "exclamationmark.triangle.fill",
            "Błąd",
            NSColor::systemOrangeColor(),
        ),
        Stage::Pinned => ("pin.fill", "Blokada", NSColor::secondaryLabelColor()),
        Stage::Updated => (
            "checkmark.circle.fill",
            "Gotowe",
            NSColor::systemGreenColor(),
        ),
    };
    let kind = if p.is_app() { "app" } else { "terminal" };
    icon(
        parent,
        rect(18., y + 11., 22., 22.),
        kind,
        &NSColor::secondaryLabelColor(),
    );
    let name = if p.is_app() {
        library
            .apps
            .iter()
            .find(|app| app.token == p.name)
            .map(|app| app.name.as_str())
            .unwrap_or(&p.name)
    } else {
        &p.name
    };
    let text = label(parent, rect(51., y + 21., 199., 19.), name, 13., true);
    text.setToolTip(Some(&NSString::from_str(&p.name)));
    label(
        parent,
        rect(51., y + 3., 285., 17.),
        &p.versions(),
        12.,
        false,
    )
    .setTextColor(Some(&NSColor::secondaryLabelColor()));
    if stage != Stage::Updated {
        let state = label(
            parent,
            rect(252., y + 21., 82., 18.),
            description,
            11.,
            true,
        );
        state.setAlignment(NSTextAlignment::Right);
        state.setTextColor(Some(&color));
    }
    icon(parent, rect(343., y + 16., 16., 16.), mark, &color);
}

pub struct Panel {
    popover: Retained<NSPopover>,
    host: Retained<NSView>,
    child: std::cell::RefCell<Option<Retained<NSView>>>,
}

impl Panel {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let popover = NSPopover::new(mtm);
        let controller = NSViewController::new(mtm);
        let host = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, 200.));
        controller.setView(&host);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setContentViewController(Some(&controller));
        Self {
            popover,
            host,
            child: Default::default(),
        }
    }

    pub fn close(&self) {
        self.popover.close();
    }

    pub fn toggle(&self, status: &NSStatusItem) {
        if self.popover.isShown() {
            self.close();
        } else if let Some(button) = status.button(self.popover.mtm()) {
            self.popover.showRelativeToRect_ofView_preferredEdge(
                button.bounds(),
                &button,
                NSRectEdge::MinY,
            );
        }
    }

    pub fn render(
        &self,
        target: &AnyObject,
        status: &NSStatusItem,
        d: &Dashboard,
        library: &Library,
    ) {
        let mtm = self.popover.mtm();
        let (done, total) = d.count();
        let (mark, tint) = if d.busy {
            ("arrow.triangle.2.circlepath", NSColor::systemBlueColor())
        } else if d.admin {
            ("lock.circle.fill", NSColor::systemOrangeColor())
        } else if d.error {
            (
                "exclamationmark.triangle.fill",
                NSColor::systemOrangeColor(),
            )
        } else if total > 0 {
            ("arrow.down.circle.fill", NSColor::systemBlueColor())
        } else if !d.queue.is_empty() {
            ("pin.circle.fill", NSColor::secondaryLabelColor())
        } else {
            ("checkmark.circle.fill", NSColor::systemGreenColor())
        };
        let count = if d.running {
            format!(" {done}/{total}")
        } else if total > 0 && !d.busy {
            format!(" {total}")
        } else {
            String::new()
        };
        if let Some(b) = status.button(mtm) {
            b.setImage(symbol(mark).as_deref());
            b.setTitle(&NSString::from_str(&count));
            b.setImagePosition(if count.is_empty() {
                NSCellImagePosition::ImageOnly
            } else {
                NSCellImagePosition::ImageLeading
            });
            b.setToolTip(Some(&NSString::from_str(&format!(
                "Brewbit · {} · {}",
                d.title, d.subtitle
            ))));
        }

        let history = &d.history.packages;
        let section = |n: usize| if n == 0 { 0. } else { 34. + 46. * n as f64 };
        let body = section(d.queue.len()) + section(history.len());
        let visible = body.min(298.);
        let header = if d.busy { 127. } else { 112. };
        let height = header + visible + 64.;
        let root = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height));
        label(
            &root,
            rect(18., height - 34., 140., 23.),
            "Brewbit",
            16.,
            true,
        );
        for (x, name, tip, action) in [
            (292., "gearshape", "Ustawienia", sel!(openSettings:)),
            (332., "ellipsis.circle", "Więcej opcji", sel!(moreActions:)),
        ] {
            let b = button(&root, target, rect(x, height - 38., 32., 30.), "", action);
            b.setImage(symbol(name).as_deref());
            b.setBordered(false);
            b.setToolTip(Some(&NSString::from_str(tip)));
            b.setEnabled(x > 300. || !d.busy);
        }
        icon(&root, rect(18., height - 91., 36., 36.), mark, &tint);
        label(
            &root,
            rect(66., height - 74., 288., 25.),
            &d.title,
            17.,
            true,
        );
        label(
            &root,
            rect(66., height - 94., 290., 20.),
            &d.subtitle,
            12.,
            false,
        )
        .setTextColor(Some(&NSColor::secondaryLabelColor()));
        if d.busy {
            let progress = NSProgressIndicator::initWithFrame(
                NSProgressIndicator::alloc(mtm),
                rect(18., height - 116., 344., 12.),
            );
            progress.setIndeterminate(!d.running);
            progress.setDisplayedWhenStopped(true);
            if d.running {
                progress.setMaxValue(total.max(1) as f64);
                progress.setDoubleValue(done as f64);
                let meter = label(
                    &root,
                    rect(272., height - 72., 88., 20.),
                    &format!("{done} z {total}"),
                    13.,
                    true,
                );
                meter.setAlignment(NSTextAlignment::Right);
            }
            root.addSubview(&progress);
            if !d.running {
                unsafe {
                    progress.startAnimation(None);
                }
            }
        }
        if body > 0. {
            divider(&root, 64. + visible);
            let scroll = NSScrollView::initWithFrame(
                NSScrollView::alloc(mtm),
                rect(0., 64., WIDTH, visible),
            );
            scroll.setDrawsBackground(false);
            scroll.setHasVerticalScroller(body > visible);
            scroll.setAutohidesScrollers(true);
            let list = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH - 16., body));
            let mut y = body;
            if !d.queue.is_empty() {
                y -= 34.;
                let heading = if d.running {
                    "Kolejka aktualizacji"
                } else if total == 0 {
                    "Zablokowane wersje"
                } else {
                    "Dostępne aktualizacje"
                };
                label(&list, rect(18., y, 337., 21.), heading, 13., true);
                for (p, s) in &d.queue {
                    y -= 46.;
                    row(&list, y, p, *s, library);
                }
            }
            if !history.is_empty() {
                y -= 34.;
                label(
                    &list,
                    rect(18., y, 210., 21.),
                    "Ostatnio zaktualizowane",
                    13.,
                    true,
                );
                let time = label(&list, rect(219., y, 140., 20.), &d.history.date, 11., false);
                time.setTextColor(Some(&NSColor::secondaryLabelColor()));
                time.setAlignment(NSTextAlignment::Right);
                for p in history {
                    y -= 46.;
                    row(&list, y, p, Stage::Updated, library);
                }
            }
            scroll.setDocumentView(Some(&list));
            root.addSubview(&scroll);
            let active = d
                .queue
                .iter()
                .position(|(_, stage)| {
                    matches!(
                        stage,
                        Stage::Upgrading | Stage::Fetching | Stage::Installing
                    )
                })
                .unwrap_or(0);
            let offset = if active > 4 {
                (active - 3) as f64 * 46.
            } else {
                0.
            };
            list.scrollPoint(NSPoint::new(0., (body - visible - offset).max(0.)));
        }
        divider(&root, 56.);
        let suggestions = library.suggestions;
        let apps = button(
            &root,
            target,
            rect(15., 11., 106., 33.),
            "Aplikacje",
            sel!(browseApps:),
        );
        apps.setToolTip(Some(&NSString::from_str(&format!(
            "Katalog · Do przejęcia: {suggestions}"
        ))));
        let check = button(
            &root,
            target,
            rect(127., 11., 106., 33.),
            "Sprawdź",
            sel!(preview:),
        );
        check.setEnabled(!d.busy);
        let (action, title) = if d.admin {
            (sel!(openTerminal:), "Autoryzuj…")
        } else if total == 0 || d.busy {
            (sel!(openLog:), "Dziennik")
        } else {
            (sel!(checkNow:), "Uaktualnij")
        };
        let install = button(&root, target, rect(239., 11., 126., 33.), title, action);
        install.setEnabled(!d.busy || crate::brew::log_path().exists());
        if !d.busy && total > 0 {
            install.setKeyEquivalent(ns_string!("\r"));
        }
        if let Some(old) = self.child.replace(Some(root.clone())) {
            old.removeFromSuperview();
        }
        self.host.setFrameSize(NSSize::new(WIDTH, height));
        self.host.addSubview(&root);
        self.popover.setContentSize(NSSize::new(WIDTH, height));
    }
}

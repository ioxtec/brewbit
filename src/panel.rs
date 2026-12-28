use crate::i18n as tr;
use crate::{
    brew::Package,
    browser::Browser,
    icons::icon_button,
    progress::{Dashboard, Stage},
};
use block2::RcBlock;
use objc2::{AnyThread, MainThreadOnly, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSData, NSPoint, NSRect, NSRectEdge, NSSize, NSString};
use std::{cell::RefCell, ptr::NonNull};

const WIDTH: f64 = 344.;
const ROW: f64 = 37.;
const SECTION: f64 = 25.;
const FOOTER: f64 = 51.;
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

pub(crate) fn label(
    parent: &NSView,
    r: NSRect,
    text: &str,
    size: f64,
    bold: bool,
) -> Retained<NSTextField> {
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

pub(crate) fn icon(parent: &NSView, r: NSRect, name: &str, color: &NSColor) {
    let view = NSImageView::initWithFrame(NSImageView::alloc(parent.mtm()), r);
    view.setImage(symbol(name).as_deref());
    view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    view.setContentTintColor(Some(color));
    parent.addSubview(&view);
}

fn divider(parent: &NSView, y: f64) {
    let line = NSBox::initWithFrame(NSBox::alloc(parent.mtm()), rect(13., y, WIDTH - 26., 1.));
    line.setBoxType(NSBoxType::Separator);
    parent.addSubview(&line);
}

fn row(parent: &NSView, y: f64, p: &Package, stage: Stage, browser: &Browser) {
    let (mark, description, color) = match stage {
        Stage::Waiting => ("circle", tr::waiting(), NSColor::secondaryLabelColor()),
        Stage::Fetching => (
            "arrow.down.circle.fill",
            tr::download(),
            NSColor::systemBlueColor(),
        ),
        Stage::Upgrading | Stage::Installing => (
            "arrow.triangle.2.circlepath",
            tr::in_progress(),
            NSColor::systemBlueColor(),
        ),
        Stage::Processed => (
            "checkmark.circle",
            tr::verify(),
            NSColor::secondaryLabelColor(),
        ),
        Stage::Failed => (
            "exclamationmark.triangle.fill",
            tr::error(),
            NSColor::systemOrangeColor(),
        ),
        Stage::Running => (
            "pause.circle",
            tr::open_app_wait(),
            NSColor::secondaryLabelColor(),
        ),
        Stage::Pinned => ("pin.fill", tr::pinned(), NSColor::secondaryLabelColor()),
        Stage::Updated => (
            "checkmark.circle.fill",
            tr::done(),
            NSColor::systemGreenColor(),
        ),
    };
    let library = browser.library.borrow();
    let app = if p.is_app() {
        library.apps.iter().find(|app| app.token == p.name)
    } else {
        None
    };
    if let Some(image) = browser.artwork(&p.name, p.is_app()) {
        let view = crate::icons::view(parent, rect(11., y + 5., 27., 27.));
        view.setImage(Some(&image));
    } else {
        let kind = if p.is_app() { "app" } else { "terminal" };
        icon(
            parent,
            rect(14., y + 8., 21., 21.),
            kind,
            &NSColor::secondaryLabelColor(),
        );
    }
    let name = app.map(|a| a.name.as_str()).unwrap_or(&p.name);
    let security = p.security > 0 && stage != Stage::Updated;
    let offset = if security {
        icon(
            parent,
            rect(42., y + 18., 13., 14.),
            "exclamationmark.shield.fill",
            &NSColor::systemOrangeColor(),
        );
        16.
    } else {
        0.
    };
    let text = label(
        parent,
        rect(42. + offset, y + 17., 181. - offset, 17.),
        name,
        12.,
        true,
    );
    let hint = if security {
        format!("{} · {}", p.name, tr::sec_priority())
    } else {
        p.name.clone()
    };
    text.setToolTip(Some(&NSString::from_str(&hint)));
    label(
        parent,
        rect(42., y + 1., 258., 16.),
        &p.versions(),
        11.,
        false,
    )
    .setTextColor(Some(&NSColor::secondaryLabelColor()));
    if stage != Stage::Updated {
        let state = label(
            parent,
            rect(222., y + 17., 82., 17.),
            description,
            11.,
            true,
        );
        state.setAlignment(NSTextAlignment::Right);
        state.setTextColor(Some(&color));
    }
    icon(parent, rect(310., y + 11., 15., 15.), mark, &color);
}

fn menu_cup() -> Option<Retained<NSImage>> {
    let svg = NSData::with_bytes(include_bytes!("../assets/BrewbitTemplate.svg"));
    let image = NSImage::initWithData(NSImage::alloc(), &svg)?;
    image.setTemplate(true);
    image.setSize(NSSize::new(18., 18.));
    Some(image)
}

struct OutsideClickMonitor(Retained<AnyObject>);

impl OutsideClickMonitor {
    fn start(popover: &NSPopover) -> Option<Self> {
        // AppKit sends global monitors only events destined for other apps.
        // Our own status button and panel keep their normal click handling.
        let weak = objc2::rc::Weak::new(popover);
        let dismiss = RcBlock::new(move |_: NonNull<NSEvent>| {
            if let Some(panel) = weak.load() {
                panel.close();
            }
        });
        let clicks =
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        NSEvent::addGlobalMonitorForEventsMatchingMask_handler(clicks, &dismiss).map(Self)
    }
}

impl Drop for OutsideClickMonitor {
    fn drop(&mut self) {
        // SAFETY: This token comes from AppKit and is removed exactly once.
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

pub struct Panel {
    outside_click: RefCell<Option<OutsideClickMonitor>>,
    mug: Option<Retained<NSImage>>,
    popover: Retained<NSPopover>,
    host: Retained<NSView>,
    child: RefCell<Option<Retained<NSView>>>,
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
            outside_click: RefCell::default(),
            mug: menu_cup(),
            popover,
            host,
            child: Default::default(),
        }
    }

    pub fn popover(&self) -> &NSPopover {
        &self.popover
    }

    pub fn stop_monitoring(&self) {
        self.outside_click.take();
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
            if self.popover.isShown() {
                self.outside_click
                    .replace(OutsideClickMonitor::start(&self.popover));
            }
        }
    }

    fn status_symbol(d: &Dashboard, total: usize) -> (&'static str, Retained<NSColor>) {
        if d.busy {
            ("arrow.triangle.2.circlepath", NSColor::systemBlueColor())
        } else if d.admin {
            ("lock.circle.fill", NSColor::systemOrangeColor())
        } else if d.error {
            (
                "exclamationmark.triangle.fill",
                NSColor::systemOrangeColor(),
            )
        } else if total > 0 || !d.sources.updates.is_empty() {
            ("arrow.down.circle.fill", NSColor::systemBlueColor())
        } else if !d.sources.notes.is_empty() {
            (
                "exclamationmark.triangle.fill",
                NSColor::systemOrangeColor(),
            )
        } else if !d.queue.is_empty() {
            ("pin.circle.fill", NSColor::secondaryLabelColor())
        } else {
            ("checkmark.circle.fill", NSColor::systemGreenColor())
        }
    }

    pub fn update_status(&self, status: &NSStatusItem, d: &Dashboard) {
        let mtm = self.popover.mtm();
        let (done, total) = d.count();
        let (mark, _) = Self::status_symbol(d, total);
        // Keep the popover anchor fixed as progress and status symbols change.
        if let Some(b) = status.button(mtm) {
            b.setImagePosition(NSCellImagePosition::ImageOnly);
            let image = if !d.busy
                && !d.admin
                && !d.error
                && total == 0
                && d.queue.is_empty()
                && !d.sources.visible()
            {
                self.mug.clone().or_else(|| symbol(mark))
            } else {
                symbol(mark)
            };
            b.setImage(image.as_deref());
            let progress = if d.running {
                tr::progress_hint(done, total)
            } else {
                String::new()
            };
            let description =
                NSString::from_str(&format!("Brewbit · {}{progress} · {}", d.title, d.subtitle));
            b.setToolTip(Some(&description));
            b.setAccessibilityLabel(Some(&description));
        }
    }

    pub fn render(
        &self,
        target: &AnyObject,
        d: &Dashboard,
        browser: &Browser,
        updater: &crate::updater::Updater,
    ) {
        let mtm = self.popover.mtm();
        let (done, total) = d.count();
        let (mark, tint) = Self::status_symbol(d, total);
        let history = &d.history.packages;
        let section = |n: usize| if n == 0 { 0. } else { SECTION + ROW * n as f64 };
        let external = d.sources.updates.len() + usize::from(!d.sources.notes.is_empty());
        let body = section(d.queue.len()) + section(external) + section(history.len());
        let visible = body.min(SECTION + 6. * ROW);
        let show_update = !d.busy && !d.admin && (total > 0 || d.sources.can_install());
        let header = if d.busy {
            96.
        } else if show_update {
            90.
        } else {
            81.
        };
        let height = header + visible + FOOTER;
        let root = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height));
        label(
            &root,
            rect(13., height - 27., 65., 20.),
            "Brewbit",
            14.,
            true,
        );
        if updater.has_update() {
            // SAFETY: installBrewbit: is implemented by the owning menu controller.
            let badge = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(if updater.pending() || updater.offered() {
                        tr::update_badge()
                    } else {
                        tr::down_self()
                    }),
                    Some(target),
                    Some(sel!(installBrewbit:)),
                    mtm,
                )
            };
            badge.setControlSize(NSControlSize::Small);
            badge.setFont(Some(&NSFont::boldSystemFontOfSize(11.)));
            badge.setBezelColor(Some(&NSColor::controlAccentColor()));
            badge.sizeToFit();
            let size = badge.frame().size;
            badge.setFrameOrigin(NSPoint::new(78., height - 17. - size.height / 2.));
            let queued = updater.restart_requested();
            let hint = NSString::from_str(if queued {
                tr::queued_restart()
            } else if !updater.pending() {
                tr::install_after_download()
            } else {
                tr::update_hint()
            });
            badge.setEnabled(!queued);
            badge.setToolTip(Some(&hint));
            badge.setAccessibilityLabel(Some(&hint));
            root.addSubview(&badge);
        }
        for (x, name, tip, action) in [
            (
                WIDTH - 131.,
                "chart.bar",
                tr::dashboard_title(),
                sel!(showDashboard:),
            ),
            (
                WIDTH - 100.,
                "magnifyingglass",
                tr::quick_search(),
                sel!(quickSearch:),
            ),
            (
                WIDTH - 69.,
                "gearshape",
                tr::settings(),
                sel!(openSettings:),
            ),
            (
                WIDTH - 38.,
                "ellipsis.circle",
                tr::more(),
                sel!(moreActions:),
            ),
        ] {
            let b = icon_button(
                &root,
                target,
                rect(x, height - 31., 28., 26.),
                name,
                tip,
                action,
            );
            b.setEnabled(action != sel!(openSettings:) || !d.busy);
        }
        let current = d
            .installing
            .as_deref()
            .map(|token| (token, true))
            .or_else(|| {
                d.queue
                    .iter()
                    .find(|(_, stage)| {
                        d.running
                            && matches!(
                                stage,
                                Stage::Fetching | Stage::Installing | Stage::Upgrading
                            )
                    })
                    .map(|(p, _)| (p.name.as_str(), p.is_app()))
            });
        if let Some(image) = current.and_then(|(token, cask)| browser.artwork(token, cask)) {
            let view = crate::icons::view(&root, rect(11., height - 71., 34., 34.));
            view.setImage(Some(&image));
        } else {
            icon(&root, rect(13., height - 69., 30., 30.), mark, &tint);
        }
        let title_width = if show_update {
            // SAFETY: checkNow: accepts the sender and reuses the manual upgrade path.
            let now = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(tr::now()),
                    Some(target),
                    Some(sel!(checkNow:)),
                    mtm,
                )
            };
            now.setFont(Some(&NSFont::systemFontOfSize(12.)));
            if let Some(image) = symbol("arrow.down.to.line") {
                now.setImage(Some(&image));
                now.setImagePosition(NSCellImagePosition::ImageLeading);
            }
            now.sizeToFit();
            let size = now.frame().size;
            let x = WIDTH - 10. - size.width;
            now.setFrameOrigin(NSPoint::new(x, height - 48. - size.height / 2.));
            now.setToolTip(Some(&NSString::from_str(tr::now_tip())));
            now.setAccessibilityLabel(Some(&NSString::from_str(tr::now_tip())));
            root.addSubview(&now);
            x - 51. - 6.
        } else if d.running {
            191.
        } else {
            280.
        };
        label(
            &root,
            rect(
                51.,
                height - if show_update { 59. } else { 55. },
                title_width,
                21.,
            ),
            &d.title,
            15.,
            true,
        );
        label(
            &root,
            rect(51., height - if show_update { 83. } else { 73. }, 280., 18.),
            &d.subtitle,
            12.,
            false,
        )
        .setTextColor(Some(&NSColor::secondaryLabelColor()));
        if d.busy {
            let progress = NSProgressIndicator::initWithFrame(
                NSProgressIndicator::alloc(mtm),
                rect(14., height - 89., WIDTH - 28., 11.),
            );
            progress.setAccessibilityLabel(Some(&NSString::from_str(&d.title)));
            progress.setIndeterminate(!d.running);
            progress.setDisplayedWhenStopped(true);
            if d.running {
                progress.setMaxValue(total.max(1) as f64);
                progress.setDoubleValue(done as f64);
                let meter = label(
                    &root,
                    rect(244., height - 55., 85., 19.),
                    &tr::progress(done, total),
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
            divider(&root, FOOTER + visible);
            let scroll = NSScrollView::initWithFrame(
                NSScrollView::alloc(mtm),
                rect(0., FOOTER, WIDTH, visible),
            );
            scroll.setDrawsBackground(false);
            scroll.setHasVerticalScroller(body > visible);
            scroll.setAutohidesScrollers(true);
            let list = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH - 16., body));
            let mut y = body;
            if !d.queue.is_empty() {
                y -= SECTION;
                let heading = if d.running {
                    tr::queue()
                } else if total == 0 {
                    tr::pins()
                } else {
                    tr::available()
                };
                label(&list, rect(13., y, 302., 18.), heading, 12., true);
                for (p, s) in &d.queue {
                    y -= ROW;
                    row(&list, y, p, *s, browser);
                }
            }
            if external > 0 {
                y -= SECTION;
                label(
                    &list,
                    rect(13., y, 302., 18.),
                    tr::sources_title(),
                    12.,
                    true,
                );
                for (i, u) in d.sources.updates.iter().enumerate() {
                    y -= ROW;
                    let workspace = NSWorkspace::sharedWorkspace();
                    let path = workspace
                        .URLForApplicationWithBundleIdentifier(&NSString::from_str(&u.bundle))
                        .and_then(|url| url.path());
                    if let Some(path) = path {
                        let image = workspace.iconForFile(&path);
                        crate::icons::view(&list, rect(11., y + 5., 27., 27.))
                            .setImage(Some(&image));
                    } else {
                        icon(
                            &list,
                            rect(14., y + 8., 21., 21.),
                            "app",
                            &NSColor::secondaryLabelColor(),
                        );
                    }
                    label(&list, rect(42., y + 17., 177., 17.), &u.name, 12., true);
                    let status = if !u.allowed() {
                        tr::pinned()
                    } else if d.sources.waiting.contains(&u.bundle) {
                        tr::open_app_wait()
                    } else {
                        ""
                    };
                    label(
                        &list,
                        rect(42., y + 1., 177., 16.),
                        &format!("{}  →  {}  {}", u.current, u.latest, status),
                        11.,
                        false,
                    )
                    .setTextColor(Some(&NSColor::secondaryLabelColor()));
                    let tip = u.open_hint();
                    let button = icon_button(
                        &list,
                        target,
                        rect(226., y + (ROW - 24.) / 2., 101., 24.),
                        "arrow.up.right.square",
                        &tip,
                        sel!(openSource:),
                    );
                    button.setTitle(&NSString::from_str(u.provider()));
                    button.setControlSize(NSControlSize::Small);
                    button.setFont(Some(&NSFont::systemFontOfSize(11.)));
                    button.setImagePosition(NSCellImagePosition::ImageTrailing);
                    button.setBordered(true);
                    button.setTag(i as isize);
                    button.setEnabled(!d.busy);
                }
                if !d.sources.notes.is_empty() {
                    y -= ROW;
                    let tip = d.sources.notes.join("\n");
                    let field = label(
                        &list,
                        rect(13., y + 10., 283., 18.),
                        &d.sources.notes[0],
                        11.,
                        false,
                    );
                    field.setToolTip(Some(&NSString::from_str(&tip)));
                    field.setTextColor(Some(&NSColor::systemOrangeColor()));
                    icon_button(
                        &list,
                        target,
                        rect(303., y + 5., 24., 26.),
                        "gearshape",
                        &tip,
                        sel!(updateSources:),
                    )
                    .setEnabled(!d.busy);
                }
            }
            if !history.is_empty() {
                y -= SECTION;
                label(&list, rect(13., y, 193., 18.), tr::recent(), 12., true);
                let time = label(&list, rect(205., y, 120., 18.), &d.history.date, 11., false);
                time.setTextColor(Some(&NSColor::secondaryLabelColor()));
                time.setAlignment(NSTextAlignment::Right);
                for p in history {
                    y -= ROW;
                    row(&list, y, p, Stage::Updated, browser);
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
                (active - 3) as f64 * ROW
            } else {
                0.
            };
            list.scrollPoint(NSPoint::new(0., (body - visible - offset).max(0.)));
        }
        divider(&root, FOOTER - 4.);
        let apps_tip = match browser.library.borrow().suggestions {
            0 => tr::open_catalog().to_owned(),
            n => tr::catalog_count(n),
        };
        let mut actions = vec![
            (
                "square.grid.2x2",
                tr::apps(),
                apps_tip.as_str(),
                sel!(browseApps:),
                true,
            ),
            (
                "arrow.clockwise",
                tr::check(),
                tr::check_tip(),
                sel!(preview:),
                !d.busy,
            ),
            (
                "doc.text",
                tr::log(),
                tr::log_tip(),
                sel!(openLog:),
                crate::brew::log_path().exists(),
            ),
        ];
        if !d.busy && d.admin {
            actions.push((
                "lock.open",
                tr::authorize(),
                tr::finish_updates(),
                sel!(openTerminal:),
                true,
            ));
        }
        let spacing = (WIDTH - 16.) / actions.len() as f64;
        for (i, (image, caption, tip, action, enabled)) in actions.into_iter().enumerate() {
            let left = 8. + spacing * i as f64;
            let button = icon_button(
                &root,
                target,
                rect(left, 7., spacing, 32.),
                image,
                tip,
                action,
            );
            button.setTitle(&NSString::from_str(caption));
            button.setFont(Some(&NSFont::systemFontOfSize(11.)));
            button.setImagePosition(NSCellImagePosition::ImageAbove);
            button.setEnabled(enabled);
            if action == sel!(openTerminal:) {
                button.setContentTintColor(Some(&NSColor::controlAccentColor()));
            }
        }
        if let Some(old) = self.child.replace(Some(root.clone())) {
            old.removeFromSuperview();
        }
        self.host.setFrameSize(NSSize::new(WIDTH, height));
        self.host.addSubview(&root);
        let size = NSSize::new(WIDTH, height);
        if self.popover.contentSize() != size {
            self.popover.setContentSize(size);
        }
    }
}

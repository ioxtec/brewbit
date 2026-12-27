use crate::{
    activity::{self, Entry, Kind, Status},
    browser::frame,
    cleanup, i18n as tr,
    panel::{icon, label},
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSColor, NSScrollView, NSTextAlignment,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSDate, NSDateFormatter, NSPoint, NSString, ns_string};

fn duration(ms: u64) -> String {
    match ms {
        0..=999 => format!("{ms} ms"),
        1000..=59999 => format!("{:.1} s", ms as f64 / 1000.),
        60000..=3599999 => format!("{} min {} s", ms / 60000, ms / 1000 % 60),
        _ => format!("{} h {} min", ms / 3600000, ms / 60000 % 60),
    }
}

pub(crate) fn action(kind: Kind) -> &'static str {
    match kind {
        Kind::Update => tr::activity_update(),
        Kind::Install => tr::activity_install(),
        Kind::Remove => tr::activity_remove(),
        Kind::Check => tr::activity_check(),
        Kind::Trash => tr::to_trash(),
        Kind::Cleanup => tr::brew_clean(),
        Kind::Dependencies => tr::unused_deps(),
        Kind::Downloads => tr::stale_files(),
        Kind::Monthly => tr::activity_monthly(),
    }
}

fn row(doc: &NSView, e: &Entry, y: f64, formatter: &NSDateFormatter) {
    let (symbol, color) = match e.status {
        Status::Success => ("checkmark.circle.fill", NSColor::systemGreenColor()),
        Status::Failed => ("xmark.circle.fill", NSColor::systemRedColor()),
        Status::Unverified => ("questionmark.circle", NSColor::systemOrangeColor()),
    };
    icon(doc, frame(4., y + 15., 16., 16.), symbol, &color);
    let title = if e.name.is_empty() {
        action(e.kind)
    } else {
        &e.name
    };
    let mut info = Vec::new();
    if e.status == Status::Failed {
        info.push(tr::activity_failed().into());
    }
    if e.status == Status::Unverified {
        info.push(tr::activity_unverified().into());
    }
    if !e.name.is_empty() {
        info.push(action(e.kind).to_string());
    }
    if !e.version.is_empty() {
        info.push(e.version.clone());
    }
    if let Some(bytes) = e.bytes {
        info.push(format!("≈ {}", cleanup::size(bytes)));
    }
    info.push(duration(e.millis));
    label(doc, frame(30., y + 23., 365., 18.), title, 13., true);
    label(
        doc,
        frame(30., y + 4., 495., 17.),
        &info.join("  ·  "),
        11.,
        false,
    )
    .setTextColor(Some(&NSColor::secondaryLabelColor()));
    let date = formatter.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(e.at as f64));
    let stamp = label(
        doc,
        frame(396., y + 23., 129., 17.),
        &date.to_string(),
        11.,
        false,
    );
    stamp.setAlignment(NSTextAlignment::Right);
    stamp.setTextColor(Some(&NSColor::secondaryLabelColor()));
}

fn content(
    mtm: MainThreadMarker,
    entries: &[Entry],
    totals: &activity::Totals,
    errors: bool,
) -> Retained<NSView> {
    let rows = entries
        .iter()
        .filter(|e| !errors || e.status == Status::Failed);
    let height = rows.clone().count() as f64 * 46.;
    let visible = height.min(322.);
    let root = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 550., visible + 70.));
    let metrics = [
        (tr::activity_updates(), totals.updates.to_string()),
        (tr::activity_errors(), totals.failed.to_string()),
        (tr::activity_duration(), duration(totals.millis)),
        (tr::activity_space(), cleanup::size(totals.bytes)),
    ];
    for (i, (caption, value)) in metrics.iter().enumerate() {
        let x = i as f64 * 138.;
        label(&root, frame(x, visible + 38., 136., 26.), value, 18., true);
        label(
            &root,
            frame(x, visible + 18., 136., 18.),
            caption,
            12.,
            false,
        )
        .setTextColor(Some(&NSColor::secondaryLabelColor()));
    }
    if entries.is_empty() {
        return root;
    }
    let scroll =
        NSScrollView::initWithFrame(NSScrollView::alloc(mtm), frame(0., 0., 550., visible));
    scroll.setHasVerticalScroller(true);
    scroll.setDrawsBackground(false);
    let doc = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., 530., height));
    let formatter = NSDateFormatter::new();
    formatter.setDateFormat(Some(ns_string!("dd.MM · HH:mm")));
    for (i, e) in rows.enumerate() {
        row(&doc, e, height - 46. * (i + 1) as f64, &formatter);
    }
    scroll.setDocumentView(Some(&doc));
    doc.scrollPoint(NSPoint::new(0., height));
    root.addSubview(&scroll);
    root
}

pub fn show(mtm: MainThreadMarker) {
    NSApplication::sharedApplication(mtm).activate();
    let data = activity::load();
    let mut errors = false;
    loop {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(tr::activity_title()));
        match &data {
            Err(e) => alert.setInformativeText(&NSString::from_str(&e.to_string())),
            Ok(entries) => {
                let totals = activity::totals(entries);
                alert.setInformativeText(&NSString::from_str(if entries.is_empty() {
                    tr::activity_empty()
                } else {
                    tr::activity_period()
                }));
                alert.setAccessoryView(Some(&content(mtm, entries, &totals, errors)));
                alert.addButtonWithTitle(ns_string!("OK"));
                if totals.failed > 0 {
                    alert.addButtonWithTitle(&NSString::from_str(if errors {
                        tr::activity_all()
                    } else {
                        tr::activity_errors()
                    }));
                }
            }
        }
        if alert.runModal() != NSAlertFirstButtonReturn + 1 {
            break;
        }
        errors = !errors;
    }
}

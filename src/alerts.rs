//! Notification policy for completed background checks.
use crate::{brew::Summary, i18n as tr, settings::Preferences};
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn hidden() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("HideOK"))
}
pub fn quiet() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("Quiet"))
}

#[allow(deprecated)]
fn notify(text: &str) {
    use objc2_foundation::{NSUserNotification, NSUserNotificationCenter};
    let n = NSUserNotification::new();
    n.setTitle(Some(ns_string!("Brewbit")));
    n.setInformativeText(Some(&NSString::from_str(text)));
    NSUserNotificationCenter::defaultUserNotificationCenter().deliverNotification(&n);
}

pub fn finish(result: &Result<Summary, String>, retrying: bool) {
    let d = NSUserDefaults::standardUserDefaults();
    let paused = Preferences::load().paused();
    let count = result.as_ref().map_or(0, |s| s.updated.len());
    let weekly = d.boolForKey(ns_string!("Weekly"));
    let start = ns_string!("WeekStart");
    let total = ns_string!("WeekUpdates");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as isize;
    if weekly {
        let since = d.integerForKey(start);
        if since == 0 {
            d.setInteger_forKey(now, start);
        }
        let sum = d.integerForKey(total) + count as isize;
        if !paused && since > 0 && now - since >= 604800 {
            notify(&tr::week_count(sum));
            d.setInteger_forKey(now, start);
            d.setInteger_forKey(0, total);
        } else {
            d.setInteger_forKey(sum, total);
        }
    } else {
        d.removeObjectForKey(start);
        d.removeObjectForKey(total);
    }
    if paused || retrying {
        return;
    }
    let issue = match result {
        Err(_) => Some(tr::check_failed()),
        Ok(s) if s.needs_admin => Some(tr::auth_required()),
        Ok(s) if s.failed => Some(tr::update_failed()),
        _ => None,
    };
    let key = ns_string!("LastAlert");
    if let Some(text) = issue {
        if d.stringForKey(key).is_none_or(|v| v.to_string() != text) {
            notify(&format!("{} · {}", text, tr::open_log()));
            // SAFETY: NSString is a valid defaults object.
            unsafe { d.setObject_forKey(Some(&NSString::from_str(text)), key) }
        }
    } else {
        d.removeObjectForKey(key);
        if count > 0 && !quiet() {
            notify(&format!("{} · {count}", tr::done()));
        }
    }
}

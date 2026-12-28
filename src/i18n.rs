//! macOS resolves the per-app language from CFBundleLocalizations at launch.
use objc2_foundation::NSBundle;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Language {
    English,
    Polish,
    German,
    Spanish,
}

fn language(code: &str) -> Language {
    match code.split(['-', '_']).next() {
        Some("pl") => Language::Polish,
        Some("de") => Language::German,
        Some("es") => Language::Spanish,
        _ => Language::English,
    }
}

static CURRENT: LazyLock<Language> = LazyLock::new(|| {
    NSBundle::mainBundle()
        .preferredLocalizations()
        .firstObject()
        .map_or(Language::English, |code| language(&code.to_string()))
});

// Each entry must supply all four translations. Rust checks format arguments
// in every language, including those not selected on the development Mac.
macro_rules! message {
    ($name:ident, $en:literal, $pl:literal, $de:literal, $es:literal) => {
        pub fn $name() -> &'static str {
            match *CURRENT {
                Language::English => $en, Language::Polish => $pl,
                Language::German => $de, Language::Spanish => $es,
            }
        }
    };
    ($name:ident($($arg:ident),+), $en:literal, $pl:literal, $de:literal, $es:literal) => {
        pub fn $name($($arg: impl std::fmt::Display),+) -> String {
            match *CURRENT {
                Language::English => format!($en, $($arg),+),
                Language::Polish => format!($pl, $($arg),+),
                Language::German => format!($de, $($arg),+),
                Language::Spanish => format!($es, $($arg),+),
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_variants_and_fallback() {
        assert_eq!(language("pl-PL"), Language::Polish);
        assert_eq!(language("de_AT"), Language::German);
        assert_eq!(language("es-MX"), Language::Spanish);
        assert_eq!(language("en"), Language::English);
        assert_eq!(language("fr"), Language::English);
    }
}

// Menu
message!(
    installing_app(app),
    "Installing {}…",
    "Instaluję {}…",
    "Installiere {}…",
    "Instalando {}…"
);
message!(
    refreshing,
    "Refreshing catalog…",
    "Odświeżam katalog…",
    "Katalog wird aktualisiert…",
    "Actualizando catálogo…"
);
message!(
    checking,
    "Checking for updates…",
    "Sprawdzam aktualizacje…",
    "Suche nach Updates…",
    "Buscando actualizaciones…"
);
message!(
    checking_available,
    "Checking for available updates…",
    "Sprawdzam dostępne aktualizacje…",
    "Suche nach verfügbaren Updates…",
    "Buscando actualizaciones disponibles…"
);
message!(
    worker_error,
    "Homebrew task failed",
    "Błąd wątku Homebrew",
    "Homebrew-Aufgabe fehlgeschlagen",
    "Falló la tarea de Homebrew"
);
message!(
    catalog_error,
    "Could not read the catalog",
    "Błąd odczytu katalogu",
    "Katalog nicht lesbar",
    "No se pudo leer el catálogo"
);
message!(
    adopt_menu(count),
    "Manage with Homebrew ({})…",
    "Do przejęcia przez Homebrew ({})…",
    "Mit Homebrew verwalten ({})…",
    "Gestionar con Homebrew ({})…"
);
message!(
    terminal_menu,
    "Finish updates in Terminal…",
    "Dokończ aktualizacje w Terminalu…",
    "Updates im Terminal abschließen…",
    "Finalizar actualizaciones en Terminal…"
);
message!(
    helper_menu,
    "Administrator helper…",
    "Pomocnik administratora…",
    "Admin-Hilfsprogramm…",
    "Asistente de administración…"
);
message!(
    settings_menu,
    "Settings…",
    "Ustawienia…",
    "Einstellungen…",
    "Ajustes…"
);
message!(
    open_log,
    "Open log",
    "Otwórz dziennik",
    "Protokoll öffnen",
    "Abrir registro"
);
message!(
    install_log,
    "Installation log",
    "Dziennik instalacji",
    "Installationsprotokoll",
    "Registro de instalación"
);
message!(
    restart,
    "Install and restart…",
    "Zainstaluj i uruchom ponownie…",
    "Installieren und neu starten…",
    "Instalar y reiniciar…"
);
message!(
    check_self,
    "Check for Brewbit updates…",
    "Sprawdź aktualizacje Brewbit…",
    "Nach Brewbit-Updates suchen…",
    "Buscar actualizaciones de Brewbit…"
);
message!(
    changes,
    "What’s new…",
    "Historia zmian…",
    "Neuerungen…",
    "Novedades…"
);
message!(
    quit,
    "Quit Brewbit",
    "Zakończ Brewbit",
    "Brewbit beenden",
    "Salir de Brewbit"
);

// Settings and permissions
message!(
    settings_title,
    "Brewbit settings",
    "Ustawienia Brewbit",
    "Brewbit-Einstellungen",
    "Ajustes de Brewbit"
);
message!(
    schedule,
    "Check Homebrew packages at launch and then",
    "Sprawdzaj pakiety Homebrew przy uruchomieniu, a następnie",
    "Homebrew-Pakete beim Start prüfen und danach",
    "Comprobar paquetes de Homebrew al iniciar y después"
);
message!(
    interval(hours),
    "Every {} h",
    "co {} godz.",
    "Alle {} Std.",
    "Cada {} h"
);
message!(
    last_check(version, time),
    "Brewbit {} · Last check {}",
    "Brewbit {} · Ostatnio: {}",
    "Brewbit {} · Zuletzt {}",
    "Brewbit {} · Última consulta {}"
);
message!(
    automatic,
    "Install updates automatically",
    "Instaluj aktualizacje automatycznie",
    "Updates automatisch installieren",
    "Instalar actualizaciones automáticamente"
);
message!(
    idle,
    "Install only after 10 minutes of inactivity",
    "Instaluj dopiero po 10 minutach bezczynności",
    "Erst nach 10 Minuten Inaktivität installieren",
    "Instalar solo tras 10 minutos de inactividad"
);
message!(
    include_auto,
    "Include apps with their own updater",
    "Uwzględniaj aplikacje z własnymi aktualizacjami",
    "Apps mit eigenen Updates einbeziehen",
    "Incluir apps con actualizador propio"
);
message!(
    login,
    "Open Brewbit at login",
    "Uruchamiaj Brewbit po zalogowaniu",
    "Brewbit bei der Anmeldung öffnen",
    "Abrir Brewbit al iniciar sesión"
);
message!(
    terminal,
    "Open Terminal when sudo needs a password",
    "Otwieraj Terminal, gdy sudo wymaga hasła",
    "Terminal öffnen, wenn sudo ein Passwort benötigt",
    "Abrir Terminal si sudo pide una contraseña"
);
message!(
    icons,
    "Download catalog icons from GitHub (CaskFlow)",
    "Pobieraj ikony katalogu z GitHuba (CaskFlow)",
    "Katalogsymbole von GitHub laden (CaskFlow)",
    "Descargar iconos de GitHub (CaskFlow)"
);
message!(
    self_update,
    "Brewbit updates",
    "Aktualizacje Brewbit",
    "Brewbit-Updates",
    "Actualizaciones de Brewbit"
);
message!(
    idle_restart,
    "Automatic · restart after 10 minutes idle",
    "Automatyczny · restart po 10 min bezczynności",
    "Automatisch · Neustart nach 10 Min. Inaktivität",
    "Automático · reiniciar tras 10 min de inactividad"
);
message!(
    confirm_restart,
    "Semi-automatic · download and wait for your click",
    "Półautomatyczny · pobierz i czekaj na kliknięcie",
    "Halbautomatisch · laden und auf Klick warten",
    "Semiautomático · descargar y esperar tu clic"
);
message!(
    manual_update,
    "Manual · check only on request",
    "Ręczny · sprawdzaj tylko na żądanie",
    "Manuell · nur auf Anfrage prüfen",
    "Manual · buscar solo a petición"
);
message!(save, "Save", "Zapisz", "Sichern", "Guardar");
message!(cancel, "Cancel", "Anuluj", "Abbrechen", "Cancelar");
message!(
    login_error,
    "Check your login items",
    "Sprawdź ustawienia autostartu",
    "Anmeldeobjekte prüfen",
    "Revisa los ítems de inicio"
);
message!(
    login_hint,
    "Open System Settings → General → Login Items & Extensions. Other settings were saved.",
    "Otwórz Ustawienia systemowe → Ogólne → Rzeczy otwierane podczas logowania i rozszerzenia. Pozostałe ustawienia zapisano.",
    "Öffne Systemeinstellungen → Allgemein → Anmeldeobjekte & Erweiterungen. Die übrigen Einstellungen wurden gesichert.",
    "Abre Ajustes del Sistema → General → Ítems de inicio y extensiones. Se guardaron los demás ajustes."
);
message!(
    terminal_error,
    "Could not open Terminal",
    "Nie udało się otworzyć Terminala",
    "Terminal konnte nicht geöffnet werden",
    "No se pudo abrir Terminal"
);
message!(
    run_upgrade,
    "Open Upgrade.command in Brewbit.app/Contents/Resources",
    "Otwórz Upgrade.command w Brewbit.app/Contents/Resources",
    "Öffne Upgrade.command in Brewbit.app/Contents/Resources",
    "Abre Upgrade.command en Brewbit.app/Contents/Resources"
);
message!(
    admin_title,
    "Updates with administrator privileges",
    "Aktualizacje z uprawnieniami administratora",
    "Updates mit Administratorrechten",
    "Actualizaciones con permisos de administrador"
);
message!(
    remove_helper,
    "Removing the helper returns updates to Homebrew and Terminal. Installed apps stay on your Mac.",
    "Usunięcie pomocnika przywróci obsługę aktualizacji przez Homebrew i Terminal. Zainstalowane aplikacje pozostaną na Macu.",
    "Nach dem Entfernen übernimmt Homebrew Updates wieder über das Terminal. Installierte Apps bleiben auf dem Mac.",
    "Al eliminar el asistente, Homebrew y Terminal volverán a gestionar las actualizaciones. Las apps instaladas permanecerán en el Mac."
);
message!(
    helper_info,
    "Helper 2.1 detects supported packages in the signed Homebrew catalog. Processes on this account can request system updates. The publisher must match and the new version must be newer, Apple-signed and notarized. The installer asks for one-time approval.\n\nBrewbit never stores your password. Remove the helper from this menu.",
    "Pomocnik 2.1 automatycznie rozpoznaje zgodne pakiety z podpisanego katalogu Homebrew. Procesy tego konta będą mogły zlecać aktualizacje systemowe. Wymagamy zgodnego wydawcy, podpisu Apple, notaryzacji i nowszej wersji. Instalator poprosi o jednorazową zgodę.\n\nBrewbit nie zapisuje hasła. Usługę usuniesz z tego samego menu.",
    "Das Hilfsprogramm 2.1 erkennt unterstützte Pakete im signierten Homebrew-Katalog. Prozesse dieses Kontos können Systemupdates anfordern. Erforderlich sind derselbe Herausgeber, eine Apple-Signatur, eine Notarisierung und eine neuere Version. Die Installation erfordert eine einmalige Zustimmung.\n\nBrewbit speichert kein Passwort. Du kannst den Dienst in diesem Menü entfernen.",
    "El asistente 2.1 detecta los paquetes compatibles del catálogo firmado de Homebrew. Los procesos de esta cuenta podrán solicitar actualizaciones del sistema. Se exige el mismo editor, firma de Apple, notarización y una versión más reciente. El instalador pedirá autorización una sola vez.\n\nBrewbit no guarda la contraseña. Puedes eliminar el servicio desde este menú."
);
message!(
    open_installer,
    "Open Installer",
    "Otwórz Instalator",
    "Installationsprogramm öffnen",
    "Abrir Instalador"
);
message!(
    installer_error,
    "Could not open macOS Installer",
    "Nie udało się otworzyć Instalatora macOS",
    "macOS-Installationsprogramm konnte nicht geöffnet werden",
    "No se pudo abrir el instalador de macOS"
);

// Catalog
message!(
    apps_title,
    "Brewbit · Apps",
    "Brewbit · Aplikacje",
    "Brewbit · Apps",
    "Brewbit · Apps"
);
message!(catalog, "Catalog", "Katalog", "Katalog", "Catálogo");
message!(
    installed,
    "Installed",
    "Zainstalowane",
    "Installiert",
    "Instaladas"
);
message!(
    suggestions,
    "To adopt",
    "Do przejęcia",
    "Übernehmen",
    "Para adoptar"
);
message!(refresh, "Refresh", "Odśwież", "Aktualisieren", "Actualizar");
message!(
    website,
    "Website",
    "Strona internetowa",
    "Website",
    "Sitio web"
);
message!(
    open_app,
    "Open app",
    "Otwórz aplikację",
    "App öffnen",
    "Abrir app"
);
message!(
    website_error,
    "Could not open the website.",
    "Nie udało się otworzyć strony internetowej.",
    "Website konnte nicht geöffnet werden.",
    "No se pudo abrir el sitio web."
);
message!(
    launch_error,
    "Could not open the app. Refresh the catalog.",
    "Nie udało się otworzyć aplikacji. Odśwież katalog.",
    "App konnte nicht geöffnet werden. Aktualisiere den Katalog.",
    "No se pudo abrir la app. Actualiza el catálogo."
);
message!(adopt, "Adopt", "Przejmij", "Übernehmen", "Adoptar");
message!(install, "Install", "Zainstaluj", "Installieren", "Instalar");
message!(
    adopt_hint,
    "Homebrew will adopt the app if it matches the package. Brewbit won’t force file replacement.",
    "Homebrew przejmie istniejącą aplikację, jeśli jest zgodna z pakietem. Brewbit nie wymusza podmiany plików.",
    "Homebrew übernimmt die App, wenn sie zum Paket passt. Brewbit erzwingt keinen Dateiaustausch.",
    "Homebrew adoptará la app si coincide con el paquete. Brewbit no forzará la sustitución de archivos."
);
message!(
    install_hint,
    "Homebrew will install the app and its dependencies. Terminal will open if a password is required.",
    "Homebrew zainstaluje aplikację wraz z zależnościami. Jeśli instalator wymaga hasła, otworzy się Terminal.",
    "Homebrew installiert die App und ihre Abhängigkeiten. Bei einer Passwortabfrage öffnet sich das Terminal.",
    "Homebrew instalará la app y sus dependencias. Se abrirá Terminal si se requiere contraseña."
);
message!(
    installed_hint,
    "Orange means unused for 30+ days. Dates and usage come from Spotlight. — means unknown.",
    "Pomarańczowy oznacza brak użycia od 30 dni. Dane ze Spotlight. Kreska oznacza brak danych.",
    "Orange bedeutet 30+ Tage ungenutzt. Daten aus Spotlight. — bedeutet unbekannt.",
    "Naranja indica 30 días o más sin uso. Datos de Spotlight. — indica datos desconocidos."
);
message!(
    suggestions_hint,
    "Possible matches outside Homebrew. Files must match for adoption.",
    "Możliwe dopasowania spoza Homebrew. Przejęcie wymaga zgodności plików.",
    "Mögliche Treffer außerhalb von Homebrew. Die Dateien müssen übereinstimmen.",
    "Posibles coincidencias fuera de Homebrew. Los archivos deben coincidir."
);
message!(
    catalog_hint,
    "Save favorites with ♥ or use + to queue apps. Search for Photoshop to see alternatives.",
    "Serce zapisuje ulubione, a plus dodaje do kolejki. Wpisz Photoshop, by znaleźć zamienniki.",
    "♥ speichert Favoriten, + fügt Apps zur Liste hinzu. Suche Photoshop für Alternativen.",
    "Usa ♥ para guardar favoritas y + para añadir a la cola. Busca Photoshop para ver alternativas."
);
message!(
    installed_count(count),
    "Installed ({})",
    "Zainstalowane ({})",
    "Installiert ({})",
    "Instaladas ({})"
);
message!(
    suggestions_count(count),
    "To adopt ({})",
    "Do przejęcia ({})",
    "Übernehmen ({})",
    "Para adoptar ({})"
);
message!(
    empty,
    "No results",
    "Brak wyników",
    "Keine Treffer",
    "Sin resultados"
);
message!(
    range(first, last, total),
    "{}–{} of {}",
    "{}–{} z {}",
    "{}–{} von {}",
    "{}–{} de {}"
);
message!(
    website_label(app),
    "Website · {}",
    "Strona internetowa · {}",
    "Website · {}",
    "Sitio web · {}"
);
message!(launch(app), "Open {}", "Otwórz {}", "{} öffnen", "Abrir {}");
message!(
    install_button,
    "Install…",
    "Zainstaluj…",
    "Installieren…",
    "Instalar…"
);
message!(
    in_brew,
    "In Homebrew",
    "W Homebrew",
    "In Homebrew",
    "En Homebrew"
);
message!(
    adopt_button,
    "Adopt…",
    "Przejmij…",
    "Übernehmen…",
    "Adoptar…"
);
message!(local, "On this Mac", "Na Macu", "Auf dem Mac", "En el Mac");

// Update status
message!(
    refresh_brew,
    "Refreshing Homebrew data",
    "Odświeżam dane Homebrew",
    "Lade Homebrew-Daten",
    "Actualizando datos de Homebrew"
);
message!(
    app_catalog,
    "App catalog",
    "Katalog aplikacji",
    "App-Katalog",
    "Catálogo de apps"
);
message!(
    looking,
    "Looking for new versions…",
    "Szukam nowszych wersji…",
    "Suche nach neuen Versionen…",
    "Buscando nuevas versiones…"
);
message!(
    updating,
    "Updating",
    "Aktualizowanie",
    "Aktualisierung",
    "Actualizando"
);
message!(fetching, "Downloading", "Pobieram", "Lade", "Descargando");
message!(
    installing,
    "Installing",
    "Instaluję",
    "Installiere",
    "Instalando"
);
message!(
    upgrading,
    "Updating",
    "Aktualizuję",
    "Aktualisiere",
    "Actualizando"
);
message!(error, "Error", "Błąd", "Fehler", "Error");
message!(
    processed,
    "Processed",
    "Przetworzono",
    "Verarbeitet",
    "Procesado"
);
message!(
    verifying,
    "Checking installed versions…",
    "Sprawdzam zainstalowane wersje…",
    "Prüfe installierte Versionen…",
    "Verificando versiones instaladas…"
);
message!(
    check_failed,
    "Check failed",
    "Nie udało się sprawdzić",
    "Prüfung fehlgeschlagen",
    "Falló la comprobación"
);
message!(
    auth_required,
    "Authorization required",
    "Wymagana autoryzacja",
    "Freigabe erforderlich",
    "Se requiere autorización"
);
message!(
    update_failed,
    "Update failed",
    "Błąd aktualizacji",
    "Update fehlgeschlagen",
    "Falló la actualización"
);
message!(
    pending(count),
    "Updates: {}",
    "Do aktualizacji: {}",
    "Updates: {}",
    "Pendientes: {}"
);
message!(
    pinned_left,
    "Pinned versions remain",
    "Pozostały blokady wersji",
    "Versionen fixiert",
    "Quedan versiones fijadas"
);
message!(
    current,
    "All up to date",
    "Wszystko aktualne",
    "Alles aktuell",
    "Todo al día"
);
message!(
    waiting_idle,
    "Installs after 10 minutes of inactivity",
    "Instalacja po 10 min bez używania Maca",
    "Installation nach 10 Min. Inaktivität",
    "Instalación tras 10 min de inactividad"
);
message!(
    finish_terminal,
    "Finish installing in Terminal",
    "Dokończ instalację w Terminalu",
    "Im Terminal abschließen",
    "Finaliza la instalación en Terminal"
);
message!(
    details,
    "See log for details",
    "Szczegóły w dzienniku",
    "Details im Protokoll",
    "Consulta el registro"
);
message!(
    checked(time),
    "Checked at {}",
    "Sprawdzono o {}",
    "Geprüft um {}",
    "Última consulta a las {}"
);

// Panel
message!(waiting, "Waiting", "Czeka", "Wartet", "En cola");
message!(download, "Downloading", "Pobieranie", "Lädt", "Descarga");
message!(in_progress, "In progress", "W toku", "Läuft", "En curso");
message!(verify, "Verifying", "Weryfikacja", "Prüfung", "Verificando");
message!(pinned, "Pinned", "Blokada", "Fixiert", "Fijado");
message!(done, "Done", "Gotowe", "Fertig", "Listo");
message!(
    progress_hint(done, total),
    " · {} of {}",
    " · {} z {}",
    " · {} von {}",
    " · {} de {}"
);
message!(
    settings,
    "Settings",
    "Ustawienia",
    "Einstellungen",
    "Ajustes"
);
message!(
    more,
    "More options",
    "Więcej opcji",
    "Weitere Optionen",
    "Más opciones"
);
message!(
    now_tip,
    "Install eligible updates now",
    "Zainstaluj teraz dostępne aktualizacje",
    "Verfügbare Updates jetzt installieren",
    "Instalar ahora las actualizaciones disponibles"
);
message!(
    progress(done, total),
    "{} of {}",
    "{} z {}",
    "{} von {}",
    "{} de {}"
);
message!(
    queue,
    "Update queue",
    "Kolejka aktualizacji",
    "Warteschlange",
    "Cola de actualizaciones"
);
message!(
    pins,
    "Pinned versions",
    "Zablokowane wersje",
    "Fixierte Versionen",
    "Versiones fijadas"
);
message!(
    available,
    "Available updates",
    "Dostępne aktualizacje",
    "Verfügbare Updates",
    "Actualizaciones disponibles"
);
message!(
    recent,
    "Recently updated",
    "Ostatnio zaktualizowane",
    "Zuletzt aktualisiert",
    "Actualizaciones recientes"
);
message!(
    open_catalog,
    "Open app catalog",
    "Otwórz katalog aplikacji",
    "App-Katalog öffnen",
    "Abrir catálogo de apps"
);
message!(
    catalog_count(count),
    "Open app catalog · To adopt: {}",
    "Otwórz katalog aplikacji · Do przejęcia: {}",
    "App-Katalog öffnen · Übernehmen: {}",
    "Abrir catálogo · Para adoptar: {}"
);
message!(apps, "Apps", "Aplikacje", "Apps", "Apps");
message!(check, "Check", "Sprawdź", "Prüfen", "Buscar");
message!(
    check_tip,
    "Check for updates without installing",
    "Sprawdź dostępne aktualizacje bez instalowania",
    "Nach Updates suchen, ohne sie zu installieren",
    "Buscar actualizaciones sin instalar"
);
message!(log, "Log", "Dziennik", "Protokoll", "Registro");
message!(
    log_tip,
    "Open the last scan log",
    "Otwórz dziennik ostatniego skanowania",
    "Letztes Prüfprotokoll öffnen",
    "Abrir el registro de la última consulta"
);
message!(
    authorize,
    "Authorize",
    "Autoryzuj",
    "Freigeben",
    "Autorizar"
);
message!(
    finish_updates,
    "Finish updates in Terminal",
    "Dokończ aktualizacje w Terminalu",
    "Updates im Terminal abschließen",
    "Finalizar actualizaciones en Terminal"
);

// Errors and feedback
message!(
    missing_catalog,
    "Homebrew catalog missing. Check for updates.",
    "Brak katalogu Homebrew. Uruchom sprawdzanie aktualizacji.",
    "Homebrew-Katalog fehlt. Suche nach Updates.",
    "Falta el catálogo de Homebrew. Busca actualizaciones."
);
message!(
    invalid_catalog,
    "Cannot verify the Homebrew catalog signature.",
    "Nie można zweryfikować podpisu katalogu Homebrew.",
    "Signatur des Homebrew-Katalogs nicht überprüfbar.",
    "No se pudo verificar la firma del catálogo de Homebrew."
);
message!(
    read_apps,
    "Could not read installed apps.",
    "Nie udało się odczytać zainstalowanych aplikacji.",
    "Installierte Apps konnten nicht gelesen werden.",
    "No se pudieron leer las apps instaladas."
);
message!(
    external,
    "Outside the main Homebrew catalog",
    "Spoza głównego katalogu Homebrew",
    "Außerhalb des Homebrew-Hauptkatalogs",
    "Fuera del catálogo principal de Homebrew"
);
message!(
    unavailable,
    "Action unavailable",
    "Niedostępna operacja",
    "Aktion nicht verfügbar",
    "Acción no disponible"
);
message!(
    changed,
    "The app changed. Refresh the catalog.",
    "Aplikacja zmieniła się. Odśwież katalog.",
    "Die App hat sich geändert. Aktualisiere den Katalog.",
    "La app ha cambiado. Actualiza el catálogo."
);
message!(
    missing_dir,
    "App folder missing",
    "Brak folderu aplikacji",
    "App-Ordner fehlt",
    "Falta la carpeta de la app"
);
message!(
    adopt_error,
    "Could not adopt this app. Homebrew requires a matching copy.",
    "Nie udało się przejąć aplikacji. Homebrew wymaga zgodnej kopii.",
    "Übernahme fehlgeschlagen. Homebrew benötigt eine übereinstimmende Kopie.",
    "No se pudo adoptar la app. Homebrew requiere una copia idéntica."
);
message!(
    install_error,
    "Installation failed. Check the installation log.",
    "Instalacja nie powiodła się. Sprawdź dziennik instalacji.",
    "Installation fehlgeschlagen. Prüfe das Installationsprotokoll.",
    "Falló la instalación. Consulta el registro de instalación."
);
message!(
    managed(app),
    "Homebrew now manages {}.",
    "Homebrew zarządza teraz aplikacją {}.",
    "Homebrew verwaltet jetzt {}.",
    "Homebrew ahora gestiona {}."
);
message!(
    invalid_name,
    "Invalid package name",
    "Nieprawidłowa nazwa pakietu",
    "Ungültiger Paketname",
    "Nombre de paquete no válido"
);
message!(
    cannot_open,
    "Cannot open Terminal.",
    "Nie można otworzyć Terminala.",
    "Terminal lässt sich nicht öffnen.",
    "No se puede abrir Terminal."
);
message!(
    first_install,
    "Finish installation in Terminal and click Refresh.",
    "Dokończ pierwszą instalację w Terminalu i wybierz Odśwież.",
    "Schließe die Installation im Terminal ab und klicke auf „Aktualisieren“.",
    "Finaliza la instalación en Terminal y pulsa Actualizar."
);
message!(
    report_error(error),
    "Invalid Homebrew report ({})",
    "Nieprawidłowy raport Homebrew ({})",
    "Ungültiger Homebrew-Bericht ({})",
    "Informe de Homebrew no válido ({})"
);
message!(
    missing_brew,
    "Homebrew not found",
    "Nie znaleziono Homebrew",
    "Homebrew nicht gefunden",
    "No se encontró Homebrew"
);
message!(
    brew_error(command),
    "Command failed: brew {}",
    "Błąd polecenia brew {}",
    "Befehl fehlgeschlagen: brew {}",
    "Falló el comando brew {}"
);
message!(
    no_sparkle,
    "Sparkle unavailable",
    "Sparkle niedostępny",
    "Sparkle nicht verfügbar",
    "Sparkle no disponible"
);
message!(
    never,
    "Not checked yet",
    "jeszcze nie sprawdzano",
    "Noch nicht geprüft",
    "Sin comprobar"
);

// Actions
message!(
    search_apps,
    "Search apps…",
    "Szukaj aplikacji…",
    "Apps suchen…",
    "Buscar apps…"
);
message!(
    search_hint,
    "Search by app or package name…",
    "Szukaj po nazwie aplikacji lub pakietu…",
    "Nach App- oder Paketnamen suchen…",
    "Buscar por nombre de app o paquete…"
);
message!(
    now,
    "Update now",
    "Uaktualnij teraz",
    "Jetzt updaten",
    "Actualizar ya"
);
message!(
    ambiguous,
    "Ambiguous installer version",
    "Niejednoznaczna wersja instalatora",
    "Mehrdeutige Installationsversion",
    "Versión del instalador ambigua"
);

// The Terminal script asks the same bundle for text so it honors per-app preferences.
message!(
    terminal_intro,
    "Brewbit · Finish Homebrew updates\nIf sudo requests an administrator password, enter it here. The characters will not appear.",
    "Brewbit · Dokończenie aktualizacji Homebrew\nJeśli sudo poprosi o hasło administratora, wpisz je tutaj. Znaki będą niewidoczne.",
    "Brewbit · Homebrew-Updates abschließen\nWenn sudo nach dem Administratorpasswort fragt, gib es hier ein. Die Zeichen bleiben unsichtbar.",
    "Brewbit · Finalizar actualizaciones de Homebrew\nSi sudo solicita la contraseña de administrador, escríbela aquí. Los caracteres no serán visibles."
);
message!(
    terminal_done,
    "Done. Choose “Check” in Brewbit to refresh the status.",
    "Gotowe. W menu Brewbit wybierz „Sprawdź”, aby odświeżyć stan.",
    "Fertig. Wähle „Prüfen“ in Brewbit, um den Status zu aktualisieren.",
    "Listo. Pulsa «Buscar» en Brewbit para actualizar el estado."
);
message!(
    terminal_failed,
    "Update failed. Check the messages above.",
    "Aktualizacja nie powiodła się. Sprawdź komunikaty powyżej.",
    "Update fehlgeschlagen. Prüfe die Meldungen oben.",
    "Falló la actualización. Revisa los mensajes anteriores."
);

message!(
    update_badge,
    "Update",
    "Aktualizacja",
    "Update",
    "Actualizar"
);
message!(
    update_hint,
    "Install the downloaded Brewbit update and restart Brewbit",
    "Zainstaluj pobraną aktualizację i uruchom Brewbit ponownie",
    "Geladenes Update installieren und Brewbit neu starten",
    "Instalar la actualización descargada y reiniciar Brewbit"
);
message!(
    install_after_download,
    "Install and restart as soon as the download is ready",
    "Zainstaluj i uruchom ponownie po pobraniu",
    "Nach dem Download installieren und neu starten",
    "Instalar y reiniciar al terminar la descarga"
);
message!(
    queued_restart,
    "Brewbit will restart once the current task finishes",
    "Brewbit uruchomi się ponownie po zakończeniu bieżącego zadania",
    "Brewbit startet nach Abschluss der Aufgabe neu",
    "Brewbit se reiniciará cuando finalice la tarea actual"
);

message!(
    ac_only,
    "Start automatic installs only on AC power",
    "Rozpoczynaj instalacje automatyczne tylko na zasilaczu",
    "Automatische Installation nur mit Netzstrom starten",
    "Iniciar instalaciones solo con corriente externa"
);
message!(
    night_only,
    "Limit automatic installation hours",
    "Ogranicz godziny automatycznych instalacji",
    "Installationszeiten einschränken",
    "Limitar horario de instalación"
);
message!(
    waiting_power,
    "Waiting for AC power",
    "Czekam na podłączenie zasilacza",
    "Warte auf Netzstrom",
    "Esperando alimentación externa"
);
message!(
    waiting_night,
    "Install window",
    "Instalacja",
    "Installation",
    "Instalación"
);
message!(
    ready_restart,
    "Ready to restart",
    "Gotowe do restartu",
    "Bereit zum Neustart",
    "Listo para reiniciar"
);
message!(
    auto_on,
    "Automatic checks every 6 hours",
    "Sprawdzanie co 6 godzin",
    "Automatische Prüfung alle 6 Stunden",
    "Comprobación cada 6 horas"
);
message!(
    auto_off,
    "Automatic updates off",
    "Automatyczne aktualizacje wyłączone",
    "Automatische Updates aus",
    "Actualizaciones automáticas desactivadas"
);
message!(
    running_app,
    "Waiting for apps to quit",
    "Czekam na zamknięcie aplikacji",
    "Warte auf das Beenden der Apps",
    "Esperando que se cierren las apps"
);
message!(open_app_wait, "Open", "Otwarta", "Offen", "Abierta");
message!(
    presentation,
    "Presentation pause",
    "Przerwa na prezentację",
    "Präsentationspause",
    "Pausa de presentación"
);
message!(
    quiet,
    "Quiet mode · only actionable alerts",
    "Tryb cichy · tylko ważne alerty",
    "Ruhemodus · nur wichtige Hinweise",
    "Modo silencioso · solo alertas importantes"
);
message!(
    weekly,
    "Weekly summary",
    "Podsumowanie tygodniowe",
    "Wochenbericht",
    "Resumen semanal"
);
message!(
    hide_ok,
    "Hide icon when up to date · reopen Brewbit to show",
    "Ukryj ikonę po aktualizacji · otwórz Brewbit, aby ją pokazać",
    "Symbol ausblenden · zum Anzeigen Brewbit öffnen",
    "Ocultar icono al día · abrir Brewbit para mostrar"
);
message!(
    window_hint,
    "Local time · same hours allow all day",
    "Czas lokalny · równe godziny oznaczają całą dobę",
    "Ortszeit · gleiche Stunden erlauben den ganzen Tag",
    "Hora local · horas iguales permiten todo el día"
);
message!(
    alerts_tab,
    "Notifications",
    "Powiadomienia",
    "Mitteilungen",
    "Avisos"
);
message!(
    rules_menu,
    "Update rules",
    "Reguły aktualizacji",
    "Update-Regeln",
    "Reglas de actualización"
);
message!(pin_rule, "Pin", "Zablokuj", "Fixieren", "Fijar");
message!(skip_rule, "Skip", "Pomiń", "Überspringen", "Omitir");
message!(remove_rule, "Remove", "Usuń", "Entfernen", "Quitar");
message!(
    next_estimate,
    "Estimated check",
    "Następne sprawdzenie ok.",
    "Nächste Prüfung ca.",
    "Próxima comprobación aprox."
);
message!(
    retry_time,
    "Retry",
    "Kolejna próba",
    "Neuer Versuch",
    "Reintento"
);
message!(
    ready_helper,
    "Installer responding",
    "Pomocnik instalacji odpowiada",
    "Installationshilfe antwortet",
    "El instalador responde"
);
message!(
    no_helper,
    "Installer unavailable",
    "Instalator niedostępny",
    "Installer nicht verfügbar",
    "Instalador no disponible"
);
message!(
    wait_ui,
    "Waiting for Brewbit windows to close",
    "Czekam na zamknięcie okien Brewbit",
    "Warte auf Schließen der Fenster",
    "Esperando cierre de ventanas"
);
message!(
    wait_task,
    "Waiting for Homebrew",
    "Czekam na Homebrew",
    "Warte auf Homebrew",
    "Esperando a Homebrew"
);
message!(
    found_self,
    "Update found",
    "Znaleziono aktualizację",
    "Update gefunden",
    "Actualización encontrada"
);
message!(
    down_self,
    "Downloading…",
    "Pobieranie…",
    "Download läuft…",
    "Descargando…"
);
message!(
    got_self,
    "Downloaded",
    "Pobrano",
    "Heruntergeladen",
    "Descargado"
);
message!(
    week_count(n),
    "Updates this week: {}",
    "Aktualizacje w tygodniu: {}",
    "Updates diese Woche: {}",
    "Actualizaciones semanales: {}"
);
message!(discover, "Discover", "Odkrywaj", "Entdecken", "Descubrir");
message!(popular, "Popular", "Popularne", "Beliebt", "Populares");
message!(
    recent_apps,
    "New arrivals",
    "Nowości",
    "Neuheiten",
    "Novedades"
);
message!(
    pending_apps,
    "Updates",
    "Aktualizacje",
    "Updates",
    "Actualizaciones"
);
message!(
    categories,
    "Categories",
    "Kategorie",
    "Kategorien",
    "Categorías"
);
message!(
    development,
    "Development",
    "Programowanie",
    "Entwicklung",
    "Desarrollo"
);
message!(design, "Design", "Grafika", "Design", "Diseño");
message!(media, "Media", "Multimedia", "Medien", "Multimedia");
message!(network, "Internet", "Internet", "Internet", "Internet");
message!(
    productivity,
    "Productivity",
    "Produktywność",
    "Produktivität",
    "Productividad"
);
message!(
    utilities,
    "Utilities",
    "Narzędzia",
    "Werkzeuge",
    "Utilidades"
);
message!(other_apps, "Other", "Pozostałe", "Sonstige", "Otras");
message!(
    popular_hint,
    "Top 100 by Homebrew installs over 30 days.",
    "100 najczęściej instalowanych aplikacji Homebrew z ostatnich 30 dni.",
    "Top 100 der Homebrew-Installationen in 30 Tagen.",
    "Las 100 apps más instaladas en Homebrew en 30 días."
);
message!(
    recent_hint,
    "Added in the past 30 days since your first catalog scan.",
    "Dodane w ostatnich 30 dniach od pierwszego skanu na tym Macu.",
    "Neu seit dem ersten Scan, maximal 30 Tage.",
    "Nuevas desde el primer análisis, hasta 30 días."
);
message!(
    catalog_update_hint,
    "Casks from the last successful update check. Manage them in the menu bar.",
    "Aplikacje z ostatniego sprawdzenia. Aktualizacjami zarządzasz w pasku menu.",
    "Apps der letzten Prüfung. Updates über die Menüleiste verwalten.",
    "Apps de la última comprobación. Gestiona las actualizaciones en la barra de menús."
);
message!(
    app_info,
    "App details",
    "Szczegóły aplikacji",
    "App-Details",
    "Detalles de la app"
);
message!(
    source_repo,
    "Repository",
    "Repozytorium",
    "Repository",
    "Repositorio"
);
message!(license_name, "License", "Licencja", "Lizenz", "Licencia");
message!(
    arch_name,
    "Package architecture",
    "Architektura pakietu",
    "Paketarchitektur",
    "Arquitectura del paquete"
);
message!(
    release_history,
    "Releases",
    "Historia wydań",
    "Versionen",
    "Versiones"
);
message!(
    missing_info,
    "No data",
    "Brak danych",
    "Keine Daten",
    "Sin datos"
);
message!(
    no_preview,
    "No screenshot available",
    "Brak zrzutu ekranu",
    "Kein Bildschirmfoto verfügbar",
    "Sin captura de pantalla"
);
message!(
    fetching_info,
    "Loading…",
    "Wczytywanie…",
    "Laden…",
    "Cargando…"
);
message!(go_back, "Back", "Wróć", "Zurück", "Volver");
message!(
    rank_error,
    "Ranking unavailable. Select Popular to retry.",
    "Ranking niedostępny. Kliknij Popularne, aby ponowić.",
    "Rangliste nicht verfügbar. Erneut auf Beliebt klicken.",
    "Clasificación no disponible. Pulsa Populares para reintentar."
);
message!(
    monthly_clean,
    "Every 30 days, delete cached downloads older than 120 days",
    "Co 30 dni usuwaj pobrania Homebrew starsze niż 120 dni",
    "Alle 30 Tage Downloads über 120 Tage löschen",
    "Cada 30 días borrar descargas de más de 120 días"
);
message!(
    clean_hint,
    "Homebrew estimates appear below. Choose Ghost Apps, caches, installers or developer tools to scan them separately.",
    "Poniżej szacunki Homebrew. Z listy wybierz Ghost Apps, pamięć podręczną, instalatory lub narzędzia programistyczne, aby je przeskanować.",
    "Unten stehen Homebrew-Schätzungen. Ghost Apps, Caches, Installer oder Entwicklertools separat auswählen und prüfen.",
    "Estimaciones de Homebrew. Elige Ghost Apps, cachés, instaladores o herramientas de desarrollo para analizarlos por separado."
);
message!(
    brew_clean,
    "Old versions and cache",
    "Stare wersje i pamięć podręczna",
    "Alte Versionen und Cache",
    "Versiones antiguas y caché"
);
message!(
    unused_deps,
    "Unused dependencies",
    "Zbędne zależności",
    "Unbenutzte Abhängigkeiten",
    "Dependencias sin usar"
);
message!(
    stale_files,
    "Old downloads and partial files",
    "Stare pobrania i pliki tymczasowe",
    "Alte und unvollständige Downloads",
    "Descargas antiguas y parciales"
);
message!(
    empty_cleanup,
    "Nothing to remove",
    "Brak plików do usunięcia",
    "Nichts zu löschen",
    "Nada que eliminar"
);
message!(remove_confirm, "Remove", "Usuń", "Löschen", "Eliminar");
message!(
    clean_confirm,
    "Homebrew cleanup is permanent. Other software may use dependencies.",
    "Usuwanie jest trwałe. Inne programy mogą korzystać z zależności.",
    "Endgültiges Löschen. Andere Programme können Abhängigkeiten verwenden.",
    "Borrado permanente. Otras apps pueden usar las dependencias."
);
message!(
    clean_changed,
    "The list changed. Scan again.",
    "Lista się zmieniła. Powtórz skanowanie.",
    "Liste geändert. Erneut prüfen.",
    "Lista modificada. Repite el análisis."
);
message!(
    remove_app,
    "Uninstall…",
    "Odinstaluj…",
    "Deinstallieren…",
    "Desinstalar…"
);
message!(
    remove_hint,
    "Homebrew will uninstall this cask. Only selected extras go to Trash. Documents and shared folders are excluded.",
    "Homebrew odinstaluje pakiet. Tylko zaznaczone pliki dodatkowe trafią do Kosza. Dokumenty i foldery współdzielone pomijamy.",
    "Homebrew entfernt das Cask. Nur ausgewählte Extras kommen in den Papierkorb. Dokumente und gemeinsame Ordner sind ausgeschlossen.",
    "Homebrew desinstalará el cask. Solo los extras marcados irán a la papelera. Se excluyen documentos y carpetas compartidas."
);
message!(
    remove_done,
    "Uninstalled",
    "Odinstalowano",
    "Deinstalliert",
    "Desinstalado"
);
message!(
    extra_failed,
    "App uninstalled. Some selected items could not be moved to Trash.",
    "Odinstalowano aplikację. Nie wszystkie zaznaczone pliki trafiły do Kosza.",
    "App entfernt. Einige Dateien konnten nicht in den Papierkorb verschoben werden.",
    "App desinstalada. No se pudieron mover todos los archivos a la papelera."
);
message!(
    no_extras,
    "No matching private caches or logs.",
    "Brak pasujących prywatnych pamięci podręcznych i dzienników.",
    "Keine passenden privaten Caches oder Protokolle.",
    "No se encontraron cachés ni registros privados."
);
message!(
    scanning_clean,
    "Analyzing space…",
    "Analizuję miejsce na dysku…",
    "Speicher wird geprüft…",
    "Analizando espacio…"
);
message!(
    clean_done,
    "Cleanup complete",
    "Sprzątanie zakończone",
    "Bereinigung abgeschlossen",
    "Limpieza completada"
);
message!(
    app_info_clean,
    "Review files…",
    "Pokaż szczegóły…",
    "Details anzeigen…",
    "Ver detalles…"
);
message!(
    cleaning,
    "Cleaning…",
    "Sprzątanie…",
    "Bereinigung…",
    "Limpiando…"
);

message!(
    permanent_clean,
    "Removal is permanent. Review the list before continuing.",
    "Usuwanie jest trwałe. Sprawdź listę przed zatwierdzeniem.",
    "Das Löschen ist dauerhaft. Bitte prüfe die Liste.",
    "La eliminación es permanente. Revisa la lista antes de continuar."
);

message!(
    migration,
    "Move packages to another Mac",
    "Przenieś pakiety na innego Maca",
    "Pakete auf einen anderen Mac übertragen",
    "Transferir paquetes a otro Mac"
);
message!(
    export_list,
    "Export Brewfile…",
    "Eksportuj Brewfile…",
    "Brewfile exportieren…",
    "Exportar Brewfile…"
);
message!(
    restore_list,
    "Restore…",
    "Przywróć…",
    "Wiederherstellen…",
    "Restaurar…"
);
message!(
    migration_hint,
    "Save the Brewfile to iCloud Drive or another folder. Open it on the new Mac and choose packages. Only Homebrew package names are saved. Versions, settings, licenses and personal data are excluded.",
    "Zapisz Brewfile w iCloud Drive lub innym folderze. Na nowym Macu otwórz plik i wybierz pakiety. Plik zawiera tylko nazwy pakietów Homebrew. Nie obejmuje wersji, ustawień, licencji ani danych użytkownika.",
    "Speichere das Brewfile in iCloud Drive oder einem anderen Ordner. Öffne es auf dem neuen Mac und wähle Pakete aus. Nur Homebrew-Paketnamen werden gespeichert. Versionen, Einstellungen, Lizenzen und persönliche Daten sind ausgeschlossen.",
    "Guarda el Brewfile en iCloud Drive u otra carpeta. Ábrelo en el nuevo Mac y elige paquetes. Solo se guardan nombres de paquetes Homebrew. Se excluyen versiones, ajustes, licencias y datos personales."
);
message!(
    restore_hint,
    "Select trusted packages to install their current versions. Homebrew may add dependencies.",
    "Zaznacz zaufane pakiety, aby zainstalować ich aktualne wersje. Homebrew może dodać zależności.",
    "Wähle vertrauenswürdige Pakete aus. Homebrew installiert aktuelle Versionen und ggf. Abhängigkeiten.",
    "Elige paquetes de confianza para instalar las versiones actuales. Homebrew puede añadir dependencias."
);
message!(
    select_one,
    "Select at least one package",
    "Zaznacz co najmniej jeden pakiet",
    "Mindestens ein Paket auswählen",
    "Selecciona al menos un paquete"
);
message!(
    missing_packages(n),
    "Missing packages: {}",
    "Brakujące pakiety: {}",
    "Fehlende Pakete: {}",
    "Paquetes que faltan: {}"
);
message!(
    exported(n, path),
    "Saved {} packages in {}",
    "Zapisano {} pakietów w {}",
    "{} Pakete gespeichert in {}",
    "{} paquetes guardados en {}"
);
message!(
    restored(n, e),
    "Installed: {} · Failed: {}",
    "Zainstalowano: {} · Błędy: {}",
    "Installiert: {} · Fehler: {}",
    "Instalados: {} · Errores: {}"
);
message!(
    empty_list,
    "Empty package list",
    "Pusta lista pakietów",
    "Leere Paketliste",
    "Lista de paquetes vacía"
);
message!(
    file_limit,
    "Brewfile too large",
    "Brewfile jest za duży",
    "Brewfile zu groß",
    "Brewfile demasiado grande"
);
message!(
    bad_line(n),
    "Unsupported Brewfile line {}. Choose a Brewbit export.",
    "Nieobsługiwany wiersz {}. Wybierz Brewfile z Brewbit.",
    "Unbekannte Zeile {}. Wähle einen Brewbit-Export.",
    "Línea no compatible {}. Elige un archivo de Brewbit."
);
message!(
    invalid_entry(name),
    "Invalid package: {}",
    "Nieprawidłowy pakiet: {}",
    "Ungültiges Paket: {}",
    "Paquete no válido: {}"
);

message!(
    activity_title,
    "History and statistics",
    "Historia i statystyki",
    "Verlauf und Statistik",
    "Historial y estadísticas"
);
message!(
    activity_period,
    "Last 30 days · Estimated space reclaimed",
    "Ostatnie 30 dni · Odzyskane miejsce jest szacunkowe",
    "Letzte 30 Tage · Freigegebener Speicher geschätzt",
    "Últimos 30 días · Espacio recuperado estimado"
);
message!(
    activity_empty,
    "No activity in the last 30 days.",
    "Brak aktywności w ostatnich 30 dniach.",
    "Keine Aktivität in den letzten 30 Tagen.",
    "Sin actividad en los últimos 30 días."
);
message!(
    activity_updates,
    "Updates",
    "Aktualizacje",
    "Updates",
    "Actualizaciones"
);
message!(activity_errors, "Failures", "Błędy", "Fehler", "Errores");
message!(
    activity_all,
    "Show all",
    "Pokaż wszystko",
    "Alle anzeigen",
    "Mostrar todo"
);
message!(
    activity_duration,
    "Time spent",
    "Czas operacji",
    "Dauer",
    "Duración"
);
message!(
    activity_space,
    "Reclaimed",
    "Odzyskano",
    "Freigegeben",
    "Recuperado"
);
message!(
    activity_unverified,
    "Unverified",
    "Niepotwierdzone",
    "Unbestätigt",
    "Sin confirmar"
);
message!(activity_failed, "Failed", "Błąd", "Fehler", "Error");
message!(
    activity_install,
    "Installation",
    "Instalacja",
    "Installation",
    "Instalación"
);
message!(
    activity_remove,
    "Uninstall",
    "Deinstalacja",
    "Deinstallation",
    "Desinstalación"
);
message!(
    activity_monthly,
    "Monthly cleanup",
    "Miesięczne czyszczenie",
    "Monatliche Bereinigung",
    "Limpieza mensual"
);
message!(
    activity_update,
    "Update",
    "Aktualizacja",
    "Update",
    "Actualización"
);
message!(
    activity_check,
    "Homebrew check",
    "Sprawdzanie Homebrew",
    "Homebrew-Prüfung",
    "Comprobación de Homebrew"
);

message!(
    sec_title,
    "Security and privacy",
    "Bezpieczeństwo i prywatność",
    "Sicherheit und Datenschutz",
    "Seguridad y privacidad"
);
message!(
    sec_scanning,
    "Checking package security…",
    "Sprawdzam bezpieczeństwo pakietów…",
    "Prüfe Paketsicherheit…",
    "Comprobando seguridad…"
);
message!(
    sec_hint,
    "Review Mac protections, app signatures and Homebrew support. The first verified Team ID per app is saved locally for comparison. OSV may receive formula names and versions. A signature does not guarantee safety.",
    "Sprawdź ochronę Maca, podpisy aplikacji i wsparcie Homebrew. Pierwszy potwierdzony Team ID aplikacji zapisujemy lokalnie do porównań. OSV może otrzymać nazwy i wersje formuł. Podpis nie gwarantuje bezpieczeństwa.",
    "Mac-Schutz, App-Signaturen und Homebrew-Support prüfen. Erste bestätigte Team-ID lokal zum Vergleich speichern. OSV kann Formelnamen und Versionen erhalten. Eine Signatur garantiert keine Sicherheit.",
    "Revisa las protecciones del Mac, firmas y soporte de Homebrew. El primer Team ID verificado se guarda localmente. OSV puede recibir nombres y versiones de fórmulas. Una firma no garantiza seguridad."
);
message!(
    sec_auto,
    "Check OSV automatically before formula updates",
    "Automatycznie sprawdzaj OSV przed aktualizacjami formuł",
    "OSV vor Formel-Updates automatisch prüfen",
    "Consultar OSV antes de actualizar fórmulas"
);
message!(
    sec_online,
    "Include OSV",
    "Sprawdź z OSV",
    "Mit OSV",
    "Incluir OSV"
);
message!(sec_local, "Without OSV", "Bez OSV", "Ohne OSV", "Sin OSV");
message!(
    sec_disabled,
    "Disabled by Homebrew",
    "Wyłączony w Homebrew",
    "Von Homebrew deaktiviert",
    "Deshabilitado por Homebrew"
);
message!(
    sec_deprecated,
    "Deprecated",
    "Wycofywany",
    "Veraltet",
    "Obsoleto"
);
message!(
    sec_abandoned,
    "No longer maintained",
    "Projekt nie jest już rozwijany",
    "Nicht mehr gepflegt",
    "Sin mantenimiento"
);
message!(
    sec_signature,
    "Signature missing or verification failed",
    "Brak podpisu lub błąd weryfikacji podpisu",
    "Signatur fehlt oder Prüfung fehlgeschlagen",
    "Firma ausente o verificación fallida"
);
message!(
    sec_signatures(n, m),
    "App signatures · {} of {}",
    "Podpisy aplikacji · {} z {}",
    "App-Signaturen · {} von {}",
    "Firmas de apps · {} de {}"
);
message!(
    sec_checked(n),
    "OSV · Formulae checked: {}",
    "OSV · Sprawdzone formuły: {}",
    "OSV · Geprüfte Formeln: {}",
    "OSV · Fórmulas comprobadas: {}"
);
message!(
    sec_partial,
    "Incomplete OSV coverage",
    "OSV nie objęło wszystkich formuł",
    "Unvollständige OSV-Abdeckung",
    "Cobertura OSV parcial"
);
message!(
    sec_fixed,
    "Fixed in",
    "Poprawka w",
    "Behoben in",
    "Corregido en"
);
message!(
    sec_support(n),
    "Support status checked: {} packages",
    "Sprawdzono status wsparcia pakietów: {}",
    "Supportstatus geprüft: {} Pakete",
    "Soporte comprobado: {} paquetes"
);
message!(
    sec_unavailable,
    "OSV unavailable · Check Homebrew and network",
    "OSV niedostępne · Sprawdź Homebrew i sieć",
    "OSV nicht verfügbar · Homebrew und Netzwerk prüfen",
    "OSV no disponible · Comprueba Homebrew y la red"
);
message!(
    sec_no_inventory,
    "Homebrew support status unavailable",
    "Brak danych o wsparciu Homebrew",
    "Homebrew-Supportstatus fehlt",
    "Sin datos de soporte de Homebrew"
);
message!(
    sec_offline,
    "OSV not queried",
    "Pominięto sprawdzanie OSV",
    "OSV nicht abgefragt",
    "OSV no consultado"
);
message!(
    sec_empty,
    "No warnings from completed checks.",
    "Zakończone kontrole nie zwróciły ostrzeżeń.",
    "Keine Warnungen bei abgeschlossenen Prüfungen.",
    "Sin avisos en las comprobaciones completadas."
);
message!(
    sec_priority,
    "OSV advisory · priority update",
    "Ostrzeżenie OSV · aktualizacja priorytetowa",
    "OSV-Warnung · Prioritätsupdate",
    "Aviso OSV · actualización prioritaria"
);
message!(
    sec_no_trust,
    "System signature check unavailable",
    "Systemowa weryfikacja podpisów niedostępna",
    "Systemsignaturprüfung nicht verfügbar",
    "Verificación de firmas no disponible"
);
message!(
    sec_metadata,
    "Signature check · unexpected file metadata",
    "Weryfikacja podpisu · niedozwolone metadane plików",
    "Signaturprüfung · unerwartete Dateimetadaten",
    "Firma · metadatos de archivo inesperados"
);
message!(
    sec_resource,
    "Signature check · missing or invalid sealed resource",
    "Weryfikacja podpisu · brak lub błąd chronionego zasobu",
    "Signaturprüfung · geschützte Ressource fehlt oder ist ungültig",
    "Firma · recurso protegido ausente o no válido"
);
message!(
    sec_gatekeeper,
    "Fails Gatekeeper check",
    "Nie przechodzi kontroli Gatekeepera",
    "Gatekeeper-Prüfung fehlgeschlagen",
    "No supera la comprobación de Gatekeeper"
);

message!(
    sources_title,
    "Other update sources",
    "Inne źródła aktualizacji",
    "Weitere Updatequellen",
    "Otras fuentes de actualizaciones"
);
message!(
    sources_hint,
    "Checks contact Apple, publishers or GitHub. Enable installation to include supported apps in scheduled updates and Update Now. Other apps open in their source.",
    "Sprawdzanie wysyła zapytania do Apple, wydawców lub GitHuba. Włącz instalację, aby objąć obsługiwane aplikacje harmonogramem i akcją Uaktualnij teraz. Pozostałe otworzysz w ich źródle.",
    "Abfragen gehen an Apple, Anbieter oder GitHub. Installation für geplante und sofortige Updates aktivieren. Andere Apps über die Quelle aktualisieren.",
    "Las consultas se envían a Apple, editores o GitHub. Activa la instalación para incluir apps compatibles en las actualizaciones programadas e inmediatas. Abre la fuente para las demás."
);
message!(
    auto_sources,
    "Install updates from selected sources",
    "Instaluj aktualizacje z wybranych źródeł",
    "Updates aus gewählten Quellen installieren",
    "Instalar actualizaciones de fuentes seleccionadas"
);
message!(
    manual_source,
    "Update at source",
    "Aktualizuj u źródła",
    "An der Quelle aktualisieren",
    "Actualizar desde la fuente"
);
message!(
    mas_missing,
    "App Store · mas is not installed",
    "App Store · brak narzędzia mas",
    "App Store · mas fehlt",
    "App Store · falta mas"
);
message!(
    mas_failed,
    "App Store · mas check failed",
    "App Store · błąd sprawdzania przez mas",
    "App Store · mas-Prüfung fehlgeschlagen",
    "App Store · error al consultar mas"
);
message!(
    mas_install,
    "Install mas and enable App Store",
    "Zainstaluj mas i włącz App Store",
    "mas installieren und App Store aktivieren",
    "Instalar mas y activar App Store"
);
message!(
    mas_ready,
    "mas installed. Click Check to refresh.",
    "Zainstalowano mas. Kliknij Sprawdź, aby odświeżyć.",
    "mas installiert. Klicke auf Prüfen.",
    "mas instalado. Pulsa Comprobar para actualizar."
);
message!(
    sources_check,
    "Save and check",
    "Zapisz i sprawdź",
    "Sichern und prüfen",
    "Guardar y comprobar"
);
message!(
    sources_scanning,
    "Checking enabled sources…",
    "Sprawdzam włączone źródła…",
    "Aktive Quellen werden geprüft…",
    "Consultando fuentes activas…"
);
message!(
    sources_partial,
    "Some sources unavailable",
    "Niepełne wyniki",
    "Einige Quellen nicht verfügbar",
    "Resultados parciales"
);
message!(
    feeds_partial(n, total),
    "Feeds checked: {} of {}",
    "Sprawdzone kanały: {} z {}",
    "Geprüfte Feeds: {} von {}",
    "Fuentes comprobadas: {} de {}"
);
message!(
    open_source(name),
    "Open update source · {}",
    "Otwórz źródło aktualizacji · {}",
    "Updatequelle öffnen · {}",
    "Abrir fuente de actualización · {}"
);

message!(
    window_start,
    "Installation start time",
    "Początek okna instalacji",
    "Beginn des Installationszeitraums",
    "Inicio del periodo de instalación"
);
message!(
    window_end,
    "Installation end time",
    "Koniec okna instalacji",
    "Ende des Installationszeitraums",
    "Fin del periodo de instalación"
);

message!(
    trash_hint,
    "Move this app to Trash? Documents, settings and background services will remain.",
    "Przenieść aplikację do Kosza? Dokumenty, ustawienia i usługi działające w tle pozostaną na Macu.",
    "App in den Papierkorb legen? Dokumente, Einstellungen und Hintergrunddienste bleiben erhalten.",
    "¿Mover la app a la papelera? Se conservarán documentos, ajustes y servicios en segundo plano."
);
message!(
    trash_failed,
    "Could not move the app to Trash. Check permissions.",
    "Nie udało się przenieść aplikacji do Kosza. Sprawdź uprawnienia.",
    "Die App konnte nicht in den Papierkorb gelegt werden. Prüfe die Zugriffsrechte.",
    "No se pudo mover la app a la papelera. Revisa los permisos."
);

message!(
    inventory_duplicate,
    "Duplicate",
    "Duplikat",
    "Duplikat",
    "Duplicada"
);
message!(
    inventory_uses(n),
    "Uses {}",
    "Użycia {}",
    "Nutzungen {}",
    "Usos {}"
);
message!(
    inventory_dates(a, b),
    "Added {} · Last used {}",
    "Dodano {} · Użyto {}",
    "Hinzugefügt {} · Zuletzt {}",
    "Añadida {} · Último uso {}"
);
message!(inventory_days(n), "{} days", "{} dni", "{} Tage", "{} días");
message!(inventory_name, "Name", "Nazwa", "Name", "Nombre");
message!(inventory_size, "Size", "Rozmiar", "Größe", "Tamaño");
message!(inventory_usage, "Usage", "Użycie", "Nutzung", "Uso");
message!(inventory_all, "All", "Wszystkie", "Alle", "Todas");
message!(
    inventory_filter,
    "Cycle through all apps and apps unused for at least 30, 60 or 90 days",
    "Pokaż wszystkie lub nieużywane od co najmniej 30, 60 lub 90 dni",
    "Alle oder seit mindestens 30, 60 oder 90 Tagen ungenutzt",
    "Todas o sin uso durante al menos 30, 60 o 90 días"
);
message!(
    inventory_loading,
    "Reading sizes and usage…",
    "Sprawdzam rozmiary i użycie…",
    "Größe und Nutzung werden ermittelt…",
    "Calculando tamaños y uso…"
);

message!(
    ghost_apps,
    "Ghost Apps · possible leftovers",
    "Ghost Apps · możliwe pozostałości",
    "Ghost Apps · mögliche Reste",
    "Ghost Apps · posibles restos"
);
message!(
    old_caches,
    "Old logs and caches",
    "Stare logi i pamięci podręczne",
    "Alte Protokolle und Caches",
    "Registros y cachés antiguos"
);
message!(
    old_installers,
    "Downloads · DMG and PKG",
    "Pobrane · DMG i PKG",
    "Downloads · DMG und PKG",
    "Descargas · DMG y PKG"
);
message!(
    trash_failure,
    "Could not move all selected items to Trash.",
    "Nie wszystkie wybrane pozycje udało się przenieść do Kosza.",
    "Nicht alle Einträge konnten in den Papierkorb verschoben werden.",
    "No se pudieron mover todos los elementos a la papelera."
);
message!(
    trash_done(n),
    "Moved to Trash · {}",
    "Przeniesiono do Kosza · {}",
    "Im Papierkorb · {}",
    "En la papelera · {}"
);
message!(
    to_trash,
    "Move to Trash",
    "Przenieś do Kosza",
    "In den Papierkorb",
    "Mover a la papelera"
);
message!(
    review_old,
    "At least 30 days old. Select items to review. Space is freed after emptying Trash.",
    "Pozycje sprzed co najmniej 30 dni. Zaznacz pliki do przeglądu. Miejsce zwolni się po opróżnieniu Kosza.",
    "Mindestens 30 Tage alt. Einträge zur Prüfung auswählen. Speicher wird nach Leeren des Papierkorbs frei.",
    "Al menos 30 días de antigüedad. Selecciona elementos para revisar. El espacio se libera al vaciar la papelera."
);
message!(
    ghost_warning,
    "An app may still exist outside the scanned folders. Check each path.",
    "Aplikacja może nadal znajdować się poza skanowanymi folderami. Sprawdź każdą ścieżkę.",
    "Apps können außerhalb der geprüften Ordner liegen. Jeden Pfad prüfen.",
    "Puede haber apps fuera de las carpetas revisadas. Comprueba cada ruta."
);
message!(
    review_selection,
    "Review selection",
    "Sprawdź zaznaczone",
    "Auswahl prüfen",
    "Revisar selección"
);
message!(review_next, "Next", "Dalej", "Weiter", "Siguiente");
message!(
    pick_item,
    "Select at least one item",
    "Zaznacz co najmniej jedną pozycję",
    "Mindestens einen Eintrag auswählen",
    "Selecciona al menos un elemento"
);

message!(
    all_apps,
    "All collections",
    "Wszystkie kolekcje",
    "Alle Sammlungen",
    "Todas las colecciones"
);
message!(
    saved_apps,
    "Favorites",
    "Ulubione",
    "Favoriten",
    "Favoritas"
);
message!(
    install_queue,
    "Install queue",
    "Kolejka instalacji",
    "Installationsliste",
    "Cola de instalación"
);
message!(
    free_apps,
    "Free picks",
    "Bezpłatne propozycje",
    "Kostenlose Auswahl",
    "Selección gratuita"
);
message!(
    open_apps,
    "Open source picks",
    "Wybór open source",
    "Open-Source-Auswahl",
    "Código abierto"
);
message!(
    alternatives,
    "Alternatives",
    "Zamienniki",
    "Alternativen",
    "Alternativas"
);
message!(
    creative_apps,
    "Creative studio",
    "Studio kreatywne",
    "Kreativstudio",
    "Estudio creativo"
);
message!(
    office_apps,
    "Work and study",
    "Praca i nauka",
    "Arbeit und Studium",
    "Trabajo y estudio"
);
message!(
    daily_apps,
    "Mac essentials",
    "Niezbędnik Maca",
    "Mac-Grundausstattung",
    "Esenciales para Mac"
);
message!(
    instead_of(name),
    "Alternative to {}",
    "Zamiennik dla {}",
    "Alternative zu {}",
    "Alternativa a {}"
);
message!(
    queue_result(done, total),
    "Installed {} of {}",
    "Zainstalowano {} z {}",
    "{} von {} installiert",
    "Instaladas {} de {}"
);
message!(
    queue_hint,
    "Review the list. Apps needing administrator access must be installed individually.",
    "Sprawdź listę. Aplikacje wymagające uprawnień administratora zainstaluj pojedynczo.",
    "Liste prüfen. Apps mit Adminrechten einzeln installieren.",
    "Revisa la lista. Instala por separado las apps que requieren permisos de administrador."
);
message!(
    add_queue,
    "Add to queue",
    "Dodaj do kolejki",
    "Zur Liste hinzufügen",
    "Añadir a la cola"
);
message!(
    remove_queue,
    "Remove from queue",
    "Usuń z kolejki",
    "Von der Liste entfernen",
    "Quitar de la cola"
);
message!(
    add_saved,
    "Add to favorites",
    "Dodaj do ulubionych",
    "Zu Favoriten hinzufügen",
    "Añadir a favoritas"
);
message!(
    remove_saved,
    "Remove from favorites",
    "Usuń z ulubionych",
    "Aus Favoriten entfernen",
    "Quitar de favoritas"
);
message!(guard_on, "Enabled", "Włączone", "Aktiv", "Activado");
message!(guard_off, "Disabled", "Wyłączone", "Inaktiv", "Desactivado");
message!(
    team_changed,
    "Signing team changed",
    "Zmiana zespołu podpisującego",
    "Signaturteam geändert",
    "Cambió el equipo de firma"
);
message!(
    no_publisher,
    "Publisher not verified",
    "Nie potwierdzono wydawcy",
    "Anbieter nicht bestätigt",
    "Editor sin verificar"
);
message!(
    notarized,
    "Apple notarization confirmed",
    "Potwierdzono notaryzację Apple",
    "Apple-Beglaubigung bestätigt",
    "Notarización de Apple confirmada"
);
message!(
    not_confirmed,
    "Notarization not confirmed",
    "Nie potwierdzono notaryzacji",
    "Beglaubigung nicht bestätigt",
    "Notarización sin confirmar"
);
message!(
    valid_signature,
    "Signature integrity verified",
    "Potwierdzono integralność podpisu",
    "Signaturintegrität bestätigt",
    "Integridad de firma verificada"
);
message!(
    publisher,
    "Signing certificate",
    "Certyfikat podpisujący",
    "Signaturzertifikat",
    "Certificado de firma"
);
message!(
    declarations,
    "Declared access purposes",
    "Deklarowane cele dostępu",
    "Deklarierte Zugriffszwecke",
    "Fines de acceso declarados"
);
message!(
    privacy_hint,
    "Declared access comes from Info.plist and code signing entitlements. Actual grants are not inspected. The first verified Team ID stays on this Mac.",
    "Deklaracje pochodzą z Info.plist i podpisu aplikacji. Brewbit nie odczytuje przyznanych uprawnień. Pierwszy potwierdzony Team ID zostaje na tym Macu.",
    "Angaben aus Info.plist und Signatur. Erteilte Rechte werden nicht geprüft. Die erste bestätigte Team-ID bleibt auf dem Mac.",
    "Declaraciones de Info.plist y de la firma. No se consultan permisos concedidos. El primer Team ID verificado se conserva en este Mac."
);
message!(access_camera, "Camera", "Kamera", "Kamera", "Cámara");
message!(
    access_mic,
    "Microphone",
    "Mikrofon",
    "Mikrofon",
    "Micrófono"
);
message!(
    access_contacts,
    "Contacts",
    "Kontakty",
    "Kontakte",
    "Contactos"
);
message!(
    access_location,
    "Location",
    "Lokalizacja",
    "Standort",
    "Ubicación"
);
message!(access_photos, "Photos", "Zdjęcia", "Fotos", "Fotos");
message!(
    access_network,
    "Local network",
    "Sieć lokalna",
    "Lokales Netzwerk",
    "Red local"
);
message!(
    access_calendars,
    "Calendars",
    "Kalendarze",
    "Kalender",
    "Calendarios"
);
message!(
    access_claims,
    "Enabled security entitlements",
    "Aktywne deklaracje w podpisie",
    "Aktive Signaturrechte",
    "Permisos declarados en la firma"
);

message!(
    archived_repo,
    "⚠ Archived GitHub repository",
    "⚠ Repozytorium GitHub w archiwum",
    "⚠ Archiviertes GitHub-Repository",
    "⚠ Repositorio de GitHub archivado"
);

message!(
    updates_menu,
    "Updates",
    "Aktualizacje",
    "Updates",
    "Actualizaciones"
);
message!(
    history_logs_menu,
    "History and Logs",
    "Historia i dzienniki",
    "Verlauf und Protokolle",
    "Historial y registros"
);

message!(
    backup_title,
    "Backups and Sync",
    "Kopie i synchronizacja",
    "Backups und Sync",
    "Copias y sincronización"
);
message!(
    profiles,
    "Homebrew profiles…",
    "Profile Homebrew…",
    "Homebrew-Profile…",
    "Perfiles de Homebrew…"
);
message!(
    cloud_off,
    "iCloud Drive is off in Brewbit. Profiles stay on this Mac.",
    "Synchronizacja iCloud Drive jest wyłączona w Brewbit. Profile zostają na tym Macu.",
    "iCloud Drive ist in Brewbit aus. Profile bleiben auf diesem Mac.",
    "iCloud Drive está desactivado en Brewbit. Los perfiles se guardan en este Mac."
);
message!(
    cloud_on,
    "iCloud Drive is on. Profiles are stored in iCloud Drive/Brewbit. Local profiles remain separate.",
    "Synchronizacja włączona. Profile są w iCloud Drive/Brewbit. Profile lokalne pozostają osobno.",
    "Synchronisierung aktiv. Profile liegen in iCloud Drive/Brewbit. Lokale Profile bleiben separat.",
    "Sincronización activa. Los perfiles están en iCloud Drive/Brewbit. Los perfiles locales se mantienen aparte."
);
message!(
    sync_on,
    "Enable iCloud Drive…",
    "Włącz iCloud Drive…",
    "iCloud Drive aktivieren…",
    "Activar iCloud Drive…"
);
message!(
    sync_off,
    "Stop syncing",
    "Wyłącz synchronizację",
    "Sync deaktivieren",
    "Desactivar sincronización"
);
message!(
    sync_now,
    "Sync now",
    "Synchronizuj teraz",
    "Jetzt synchronisieren",
    "Sincronizar ahora"
);
message!(
    synced,
    "Files saved in iCloud Drive/Brewbit. Delivery depends on iCloud.",
    "Zapisano pliki w iCloud Drive/Brewbit. Czas przesłania zależy od iCloud.",
    "Dateien in iCloud Drive/Brewbit gespeichert. Übertragung durch iCloud.",
    "Archivos guardados en iCloud Drive/Brewbit. La entrega depende de iCloud."
);
message!(
    sync_consent,
    "Share this Mac’s name, app list, up to 100 recent app events and Homebrew schedule via iCloud Drive at scheduled checks. An existing cloud schedule replaces this Mac’s schedule and can enable automatic installs. Turning sync off keeps files in iCloud.",
    "Przy planowych kontrolach Brewbit zapisze w iCloud Drive nazwę Maca, listę aplikacji, do 100 ostatnich zdarzeń i harmonogram Homebrew. Harmonogram z chmury zastąpi lokalny i może włączyć automatyczne instalacje. Wyłączenie synchronizacji pozostawi pliki w iCloud.",
    "Bei geplanten Prüfungen teilt Brewbit Mac-Name, App-Liste, bis zu 100 App-Ereignisse und Homebrew-Zeitplan über iCloud Drive. Der Cloud-Zeitplan ersetzt den lokalen und kann automatische Installationen aktivieren. Nach dem Abschalten bleiben die Dateien in iCloud.",
    "En revisiones programadas se comparten el nombre del Mac, las apps, hasta 100 eventos y el horario de Homebrew en iCloud Drive. El horario existente sustituye al local y puede activar instalaciones automáticas. Al desactivar, los archivos permanecen en iCloud."
);
message!(
    cloud_missing,
    "Check iCloud Drive and local file access.",
    "Sprawdź dostęp do iCloud Drive i plików lokalnych.",
    "Zugriff auf iCloud Drive und lokale Dateien prüfen.",
    "Comprueba el acceso a iCloud Drive y archivos locales."
);
message!(
    bad_schedule,
    "Invalid schedule.",
    "Nieprawidłowy harmonogram.",
    "Ungültiger Zeitplan.",
    "Horario no válido."
);
message!(
    profile_hint,
    "Save the current Homebrew list or review missing packages before installing. Nothing is removed.",
    "Zapisz listę pakietów Homebrew lub przejrzyj brakujące przed instalacją. Nic nie zostanie usunięte.",
    "Homebrew-Liste speichern oder fehlende Pakete vor der Installation prüfen. Nichts wird entfernt.",
    "Guarda la lista de Homebrew o revisa los paquetes pendientes antes de instalar. No se elimina nada."
);
message!(profile_home, "Home", "Dom", "Privat", "Casa");
message!(profile_work, "Work", "Praca", "Arbeit", "Trabajo");
message!(
    profile_dev,
    "Development",
    "Programowanie",
    "Entwicklung",
    "Desarrollo"
);
message!(
    overwrite_profile,
    "Replace this saved profile?",
    "Zastąpić zapisany profil?",
    "Gespeichertes Profil ersetzen?",
    "¿Reemplazar el perfil guardado?"
);
message!(
    no_profile,
    "Save this profile first.",
    "Najpierw zapisz ten profil.",
    "Profil zuerst speichern.",
    "Primero guarda este perfil."
);
message!(
    compare_macs,
    "Compare Macs…",
    "Porównaj Maki…",
    "Macs vergleichen…",
    "Comparar Macs…"
);
message!(
    no_macs,
    "No other Mac yet. Enable sync on another Mac using the same iCloud Drive.",
    "Brak danych z drugiego Maca. Włącz na nim synchronizację z tym samym iCloud Drive.",
    "Noch kein anderer Mac. Sync auf einem weiteren Mac mit demselben iCloud Drive aktivieren.",
    "Activa la sincronización en otro Mac con el mismo iCloud Drive."
);
message!(
    compare_hint,
    "+ Only on this Mac or a different version. History follows each list.",
    "+ Tylko na wskazanym Macu lub inna wersja. Pod każdą listą jest historia.",
    "+ Nur auf dem jeweiligen Mac oder andere Version. Verlauf unter jeder Liste.",
    "+ Solo en el Mac indicado u otra versión. Historial debajo de cada lista."
);
message!(
    cloud_failed,
    "Last sync failed. Check iCloud Drive and try again. Profiles use the cloud folder.",
    "Ostatnia synchronizacja nie powiodła się. Sprawdź iCloud Drive i spróbuj ponownie. Profile korzystają z folderu w chmurze.",
    "Letzte Synchronisierung fehlgeschlagen. iCloud Drive prüfen und erneut versuchen. Profile nutzen den Cloud-Ordner.",
    "Error en la última sincronización. Comprueba iCloud Drive y vuelve a intentarlo. Los perfiles usan la carpeta en la nube."
);

message!(
    rollback_title,
    "Previous app versions",
    "Poprzednie wersje aplikacji",
    "Frühere App-Versionen",
    "Versiones anteriores"
);
message!(
    rollback_action,
    "Restore",
    "Przywróć",
    "Wiederherstellen",
    "Restaurar"
);
message!(
    rollback_on(gb, days),
    "Local backups · {} GB · {} days",
    "Kopie lokalne · {} GB · {} dni",
    "Lokale Kopien · {} GB · {} Tage",
    "Copias locales · {} GB · {} días"
);
message!(
    rollback_off,
    "Saving new copies is off.",
    "Zapisywanie nowych kopii jest wyłączone.",
    "Neue Kopien sind deaktiviert.",
    "Las nuevas copias están desactivadas."
);
message!(
    no_copies,
    "No matching previous versions. Enable backups before the next update.",
    "Brak pasujących kopii. Włącz zapisywanie kopii przed kolejną aktualizacją.",
    "Keine passenden Kopien. Vor dem nächsten Update aktivieren.",
    "No hay copias compatibles. Actívalas antes de actualizar."
);
message!(
    keep_copies,
    "Keep a copy before updating",
    "Zachowuj kopię przed aktualizacją",
    "Vor dem Update eine Kopie sichern",
    "Guardar una copia antes de actualizar"
);
message!(retain_days(n), "{} days", "{} dni", "{} Tage", "{} días");
message!(
    retention_saved,
    "Backup settings saved.",
    "Zapisano ustawienia kopii.",
    "Einstellungen gespeichert.",
    "Preferencias guardadas."
);
message!(
    retention_hint,
    "For supported signed apps updated by Brewbit. Older copies beyond either limit are deleted when saving and during checks. Updates may proceed without a copy.",
    "Dotyczy obsługiwanych, podpisanych aplikacji aktualizowanych przez Brewbit. Przy zapisie i podczas kontroli starsze kopie przekraczające limit miejsca lub wieku zostaną usunięte. Aktualizacja może odbyć się bez kopii.",
    "Für unterstützte signierte Apps. Alte Kopien über dem Zeit- oder Speicherlimit werden beim Speichern und Prüfen gelöscht. Updates sind auch ohne Kopie möglich.",
    "Para apps firmadas compatibles. Al guardar y revisar se eliminan las copias que superan el límite de tiempo o espacio. Las actualizaciones pueden continuar sin copia."
);
message!(
    rollback_hint,
    "⚠ Opening failed or macOS reported a crash for the new version. Quit the app before restoring.",
    "⚠ Nie udało się otworzyć aplikacji lub macOS zgłosił awarię nowej wersji. Zamknij aplikację przed przywróceniem.",
    "⚠ Start fehlgeschlagen oder Absturz der neuen Version gemeldet. App vor Wiederherstellung beenden.",
    "⚠ Error al abrir o fallo de la nueva versión. Cierra la app antes de restaurar."
);
message!(
    rollback_confirm,
    "Replace the installed app? Older versions may lack security fixes. Data is not restored and may be incompatible. Brewbit will skip this version for external updates.",
    "Zastąpić zainstalowaną aplikację? Starsza wersja może nie mieć poprawek bezpieczeństwa. Dane pozostaną bez zmian i mogą być niezgodne. Przy aktualizacjach zewnętrznych Brewbit pominie wycofaną wersję.",
    "Installierte App ersetzen? Sicherheitsupdates können fehlen. Daten bleiben unverändert und eventuell inkompatibel. Brewbit überspringt diese externe Version.",
    "¿Reemplazar la app? Pueden faltar parches de seguridad. Los datos no cambian y podrían ser incompatibles. Brewbit omitirá esta versión externa."
);
message!(
    receipt_warning,
    "Homebrew will still report the newer version. Only the app bundle changes.",
    "Homebrew nadal będzie zgłaszać nowszą wersję. Zmieni się tylko pakiet .app.",
    "Homebrew zeigt weiterhin die neuere Version. Nur die App wird ersetzt.",
    "Homebrew seguirá indicando la versión más nueva. Solo cambia la app."
);
message!(
    rollback_done,
    "Previous version restored.",
    "Przywrócono poprzednią wersję.",
    "Frühere Version wiederhergestellt.",
    "Se restauró la versión anterior."
);
message!(
    rollback_denied,
    "Could not restore. Check the version, signature, compatibility and write access.",
    "Nie udało się przywrócić. Sprawdź wersję, podpis, zgodność i uprawnienia do zapisu.",
    "Version, Signatur, Kompatibilität und Schreibzugriff prüfen.",
    "Comprueba la versión, firma, compatibilidad y permisos de escritura."
);

message!(
    retain_size(n),
    "Storage limit · {} GB",
    "Limit miejsca · {} GB",
    "Speicherlimit · {} GB",
    "Límite de espacio · {} GB"
);
message!(
    dashboard_title,
    "Dashboard",
    "Przegląd Maca",
    "Übersicht",
    "Panel del Mac"
);
message!(
    dashboard_error,
    "Cannot load the dashboard.",
    "Nie można otworzyć przeglądu Maca.",
    "Übersicht nicht verfügbar.",
    "No se puede abrir el panel."
);
message!(
    quick_search,
    "Quick Search…",
    "Szybkie wyszukiwanie…",
    "Schnellsuche…",
    "Búsqueda rápida…"
);

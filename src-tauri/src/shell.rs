//! Windows, tray and native notifications.
use crate::App;
use chrono::{Duration, Utc};
use serde_json::json;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use tidy_core::host::Signal;
use tidy_core::time::*;
use tidy_core::Result;

pub fn build(app: &AppHandle, hidden: bool) -> tauri::Result<()> {
    let mut main = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Tidy").inner_size(1240.0, 800.0).min_inner_size(820.0, 560.0).visible(false);
    #[cfg(target_os = "macos")]
    {
        main = main.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(18.0, 24.0));
    }
    let main = main.build()?;
    if !hidden { main.show()?; }

    let mut tray = TrayIconBuilder::with_id("tray").tooltip("Tidy").show_menu_on_left_click(true).menu(&menu(app)?)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "companion" => { let _ = set_companion(app, !companion_on(app)); }
            "quit" => app.exit(0),
            id => if let Some(r) = id.strip_prefix("item:") { open_event(app, r); }
        });
    if cfg!(target_os = "macos") {
        tray = tray.icon_templated(Image::from_bytes(include_bytes!("../../assets/mascot/tray.png"))?);
    } else if let Some(i) = app.default_window_icon() { tray = tray.icon(i.clone()); }
    tray.build(app)?;
    if companion_on(app) { open_companion(app)?; }
    Ok(())
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let m = Menu::new(app)?;
    let state = app.state::<App>();
    let (next, tz) = {
        let s = state.store.lock().unwrap();
        let now = Utc::now();
        let next: Vec<_> = s.items(now, now + Duration::days(7), now).unwrap_or_default().into_iter().filter(|i| i.start.as_deref() >= Some(&*stamp(now))).take(5).collect();
        (next, parse_tz(&s.tz()).unwrap_or(Tz::UTC))
    };
    for i in &next {
        let at = i.start.as_deref().and_then(|s| parse_stamp(s).ok()).map(|a| to_local(a, tz)).unwrap_or_default();
        let when = if i.all_day { at.format("%a").to_string() } else { at.format("%a %H:%M").to_string() };
        m.append(&MenuItem::with_id(app, format!("item:{}", i.r#ref), format!("{when}  {}", i.title.chars().take(48).collect::<String>()), true, None::<&str>)?)?;
    }
    if next.is_empty() { m.append(&MenuItem::new(app, "Nothing in the next 7 days", false, None::<&str>)?)?; }
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(app, "open", "Open Tidy", true, None::<&str>)?)?;
    m.append(&CheckMenuItem::with_id(app, "companion", "Desktop companion", true, companion_on(app), None::<&str>)?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(app, "quit", "Quit and stop the schedule", true, None::<&str>)?)?;
    Ok(m)
}

pub fn refresh_tray(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(t), Ok(m)) = (handle.tray_by_id("tray"), menu(&handle)) { let _ = t.set_menu(Some(m)); }
    });
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn open_event(app: &AppHandle, r: &str) {
    show_main(app);
    let _ = app.emit_to("main", "open-event", r);
}

pub fn on_signal(app: &AppHandle, s: Signal) {
    match s {
        Signal::Changed => {
            let _ = app.emit("changed", ());
            refresh_tray(app);
        }
        Signal::Notice { notice, primary } => {
            let _ = app.emit("notice", &notice);
            if primary && notice.kind != "done" {
                let title = match notice.kind.as_str() {
                    "job_failed" => format!("{} failed", notice.title),
                    "missed" => format!("{} was missed", notice.title),
                    _ => notice.title.clone(),
                };
                let _ = app.notification().builder().title(title).body(&notice.body).show();
            }
        }
        Signal::Error(e) => { let _ = app.emit("problem", e); }
    }
}

// ---- companion ----

pub fn companion_on(app: &AppHandle) -> bool {
    app.state::<App>().store.lock().unwrap().setting("companion").ok().flatten().as_deref() == Some("on")
}

fn open_companion(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window("companion").is_some() { return Ok(()); }
    let w = WebviewWindowBuilder::new(app, "companion", WebviewUrl::App("index.html#companion".into()))
        .title("Tidy companion").inner_size(148.0, 148.0).resizable(false).decorations(false).transparent(true).shadow(false)
        .always_on_top(true).skip_taskbar(true).visible_on_all_workspaces(true).focused(false).accept_first_mouse(true).visible(false).build()?;
    let saved = app.state::<App>().store.lock().unwrap().setting("companion_pos").ok().flatten()
        .and_then(|p| p.split_once(',').and_then(|(x, y)| Some(PhysicalPosition::new(x.parse::<i32>().ok()?, y.parse::<i32>().ok()?))));
    // Ignore a saved spot on a display that's no longer connected.
    let visible = |p: &PhysicalPosition<i32>| w.available_monitors().unwrap_or_default().iter().any(|m| {
        let (o, s) = (m.position(), m.size());
        p.x >= o.x && p.y >= o.y && p.x < o.x + s.width as i32 - 60 && p.y < o.y + s.height as i32 - 60
    });
    if let Some(p) = saved.filter(visible) { w.set_position(p)?; } else if let Some(m) = w.primary_monitor()? {
        let f = m.scale_factor();
        w.set_position(PhysicalPosition::new(m.position().x + m.size().width as i32 - (190.0 * f) as i32, m.position().y + m.size().height as i32 - (250.0 * f) as i32))?;
    }
    w.show()
}

pub fn save_companion(app: &AppHandle) {
    if let Some(p) = app.get_webview_window("companion").and_then(|w| {
        // Remember the bottom-right corner's window, whatever size the bubble made it.
        let (p, s, f) = (w.outer_position().ok()?, w.outer_size().ok()?, w.scale_factor().ok()?);
        let side = (148.0 * f) as i32;
        Some((p.x + s.width as i32 - side, p.y + s.height as i32 - side))
    }) {
        let _ = app.state::<App>().store.lock().unwrap().set_setting("companion_pos", &format!("{},{}", p.0, p.1));
    }
}

pub fn set_companion(app: &AppHandle, on: bool) -> Result<()> {
    if !on { save_companion(app); }
    app.state::<App>().store.lock().unwrap().set_setting("companion", if on { "on" } else { "off" })?;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if on { let _ = open_companion(&handle); } else if let Some(w) = handle.get_webview_window("companion") { let _ = w.destroy(); }
        let _ = handle.emit("settings", json!({"companion": on}));
    });
    refresh_tray(app);
    Ok(())
}

/// Resizes around the bottom-right corner so the raccoon stays put while its bubble opens.
pub fn size_companion(app: &AppHandle, w: f64, h: f64) {
    let Some(win) = app.get_webview_window("companion") else { return };
    let (Ok(p), Ok(s), Ok(f)) = (win.outer_position(), win.outer_size(), win.scale_factor()) else { return };
    let (nw, nh) = ((w * f).round() as i32, (h * f).round() as i32);
    let _ = win.set_size(LogicalSize::new(w, h));
    let _ = win.set_position(PhysicalPosition::new(p.x + s.width as i32 - nw, p.y + s.height as i32 - nh));
}

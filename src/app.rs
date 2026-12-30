mod actions;
mod analysis;
mod archive;
mod client;
mod context;
mod depth;
mod dossier;
mod facts;
mod game_clock;
mod gameplay;
mod guide;
mod input;
mod jungle;
mod jungle_cache;
mod live;
mod messaging;
mod profile;
mod query;
mod recommend;
mod review;
mod rewards;
mod scouting;
mod state;
mod tags;
mod view;
mod workspace;
slint::include_modules!();
#[cfg(test)]
#[path = "../tests/fixtures/demo.rs"]
mod demo;
mod desktop;
#[cfg(test)]
#[path = "../tests/ui/diagnostic.rs"]
mod diagnostic;
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};
use std::time::Duration;
fn run(software: bool) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(test)]
    let begin = std::time::Instant::now();
    if software {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let main = NativeApp::new()?;
    let sel = Selection::new()?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()?;
    let (shared, bus) = state::start(&rt, cfg!(test));
    let tray = desktop::Tray::new(bus.clone(), cfg!(test)).map(std::rc::Rc::new);
    let tray_ok = tray.is_some();
    for d in [main.global::<Data>(), sel.global::<Data>()] {
        let sender = bus.clone();
        d.on_act(move |op, i, v| sender.send(op.as_str(), i, v.into()));
    }
    let mw = main.as_weak();
    main.global::<Data>().on_frame(move |k| {
        if let Some(app) = mw.upgrade() {
            desktop::frame(app.window(), k)
        }
    });
    let sw = sel.as_weak();
    sel.global::<Data>().on_frame(move |k| {
        if let Some(app) = sw.upgrade() {
            desktop::frame(app.window(), k)
        }
    });
    main.window().on_close_requested(move || {
        if !tray_ok {
            let _ = slint::quit_event_loop();
        }
        CloseRequestResponse::HideWindow
    });
    let close_bus = bus.clone();
    sel.window().on_close_requested(move || {
        close_bus.send("select", 0, String::new());
        CloseRequestResponse::HideWindow
    });
    let mut imgs = view::Images::default();
    {
        let s = shared.lock().unwrap();
        view::main(&main.global::<Data>(), &s, &imgs);
    }
    #[cfg(test)]
    diagnostic::conceal(main.window());
    main.show()?;
    #[cfg(test)]
    diagnostic::conceal(main.window());
    #[cfg(not(test))]
    desktop::place(main.window(), false);
    #[cfg(test)]
    let check = diagnostic::exercise(&main, &sel, shared.clone(), tray.clone(), begin)?;
    let mut last = 0;
    let mut last_show = 0;
    let mut last_center = 0;
    let mut last_sec = u64::MAX;
    let mut displayed_clock = None;
    let mut showing = false;
    let mut first_open = true;
    let mut keys = (false, 0u32);
    let pulse = Timer::default();
    pulse.start(TimerMode::Repeated, Duration::from_millis(25), move || {
        let Ok(s) = shared.try_lock() else { return };
        if s.quit {
            let _ = slint::quit_event_loop();
            return;
        }
        let sec = s.now() / 200;
        let changed = s.revision != last;
        if !changed && last_sec == sec {
            return;
        }
        if changed {
            last = s.revision;
            if s.request_main != last_show {
                last_show = s.request_main;
                #[cfg(test)]
                diagnostic::conceal(main.window());
                let _ = main.show();
                if !cfg!(test) {
                    desktop::focus(main.window())
                }
            }
            let key_setup = (s.prefs.shortcuts && !cfg!(test), s.hotkey_mask());
            if !cfg!(test) && key_setup != keys {
                keys = key_setup;
                if let Some(t) = tray.as_ref() {
                    t.keys(keys.0, keys.1)
                }
            }
            imgs.sync(&s);
            if main.window().is_visible() {
                view::main(&main.global::<Data>(), &s, &imgs)
            }
            if s.show_select {
                view::selection(&sel.global::<Data>(), &s, &imgs)
            }
        }
        if main.window().is_visible() {
            let stamp = game_clock::seconds(&s);
            let refresh = changed || displayed_clock != stamp;
            if displayed_clock != stamp {
                displayed_clock = stamp;
                let d = main.global::<Data>();
                let slot = game_clock::slot(stamp);
                if d.get_clock_slot() != slot {
                    d.set_clock_slot(slot)
                }
                d.set_clock_time(stamp.map(analysis::duration).unwrap_or_default().into());
            }
            if refresh {
                context::refresh(&main.global::<Data>(), &s, stamp);
            }
            let notice = s
                .accept
                .deadline
                .map(|d| {
                    format!(
                        "匹配成功    ·    {} 秒后自动接受",
                        d.saturating_sub(s.now()).div_ceil(1000)
                    )
                })
                .unwrap_or_default();
            main.global::<Data>().set_ready(notice.into());
        }
        last_sec = sec;
        let win = sel.window();
        if showing != s.show_select {
            if s.show_select {
                let old = desktop::foreground();
                #[cfg(test)]
                diagnostic::conceal(win);
                if win.show().is_ok() {
                    showing = true;
                    if first_open {
                        // The monitor scale is available after showing the secondary HWND.
                        let scale = main.window().scale_factor();
                        win.set_size(slint::PhysicalSize::new(
                            (409.0 * scale).round() as u32,
                            (472.0 * scale).round() as u32,
                        ));
                        first_open = false;
                    }
                    #[cfg(test)]
                    diagnostic::conceal(win);
                    #[cfg(not(test))]
                    desktop::place(win, true);
                    desktop::restore_focus(win, old);
                }
            } else {
                showing = false;
                let _ = win.hide();
            }
        }
        if last_center != s.center && !cfg!(test) {
            last_center = s.center;
            desktop::place(main.window(), false);
            desktop::place(sel.window(), true);
        }
    });
    slint::run_event_loop_until_quit()?;
    drop(pulse);
    #[cfg(test)]
    if !check.passed.get() {
        return Err("界面自检未通过".into());
    }
    Ok(())
}

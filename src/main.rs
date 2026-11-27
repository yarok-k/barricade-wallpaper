use gtk::gio::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, Application, ApplicationWindow, CssProvider, StyleContext};
use std::cell::RefCell;
use std::rc::Rc;
use ui::Ui;

mod lib;
mod ui;

#[derive(Default)]
struct Wallpapers {
    started: bool,
    path: Option<String>,
    items: Vec<(gdk::Monitor, ApplicationWindow, Ui)>,
}

fn main() -> Result<(), anyhow::Error> {
    let app = Application::builder()
        .application_id("ru.bst.Barricade.wallpaper")
        .flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    app.connect_startup(|app| {
        std::mem::forget(app.hold());
    });

    let state = Rc::new(RefCell::new(Wallpapers::default()));

    app.connect_command_line(move |app, cmd| {
        let parsed = match lib::flags::parse(cmd.arguments(), cmd.cwd()) {
            Ok(p) => p,
            Err(e) => {
                if e.use_stderr() {
                    eprintln!("{e}");
                    return 1;
                }
                println!("{e}");
                return 0;
            }
        };

        let mut st = state.borrow_mut();

        if !st.started {
            // Первый запуск: окна на все текущие мониторы (без картинки,
            // чтобы неудачная загрузка не мешала созданию окон)
            st.started = true;
            let display = gdk::Display::default().expect("Нет gdk::Display");

            for i in 0..display.n_monitors() {
                if let Some(m) = display.monitor(i) {
                    add_monitor(app, &mut st, m);
                }
            }

            // Hotplug: подключили монитор — добавляем окно
            let app2 = app.clone();
            let state2 = state.clone();
            display.connect_monitor_added(move |_, m| {
                add_monitor(&app2, &mut state2.borrow_mut(), m.clone());
            });

            // Отключили монитор — закрываем его окно
            let state3 = state.clone();
            display.connect_monitor_removed(move |_, m| {
                state3.borrow_mut().items.retain(|(mon, win, _)| {
                    if mon == m {
                        win.close();
                        false
                    } else {
                        true
                    }
                });
            });
        } else if parsed.update {
            // Пересобираем окна на всех актуальных мониторах
            rebuild_windows(app, &mut st);
        }

        // Применяем новую картинку (если передан -f) или восстанавливаем текущую после -u
        let target_path: Option<String> = parsed.file.or_else(|| {
            if parsed.update {
                st.path.clone()
            } else {
                None
            }
        });

        if let Some(p) = target_path {
            if !apply_wallpaper(&mut st, &p) {
                return 1;
            }
        }
    0
    });

    app.run();
    Ok(())
}

fn add_monitor(app: &Application, st: &mut Wallpapers, monitor: gdk::Monitor) {
    match create_window(app, &monitor, st.path.as_deref()) {
        Ok((win, ui)) => st.items.push((monitor, win, ui)),
        Err(e) => eprintln!("Ошибка UI: {e}"),
    }
}

fn apply_wallpaper(st: &mut Wallpapers, path: &str) -> bool {
    let mut ok = true;
    for (_, _, ui) in &st.items {
        if let Err(e) = ui.set_wallpaper(path) {
            eprintln!("Не удалось загрузить {path}: {e}");
            ok = false;
        }
    }
    if ok {
        st.path = Some(path.to_string());
    }
    ok
}

fn create_window(
    app: &Application,
    monitor: &gdk::Monitor,
    path: Option<&str>,
) -> Result<(ApplicationWindow, Ui), Box<dyn std::error::Error>> {
    let win = ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .build();

    gtk_layer_shell::init_for_window(&win);
    gtk_layer_shell::set_monitor(&win, monitor);
    gtk_layer_shell::set_namespace(&win, "wallpaper");
    gtk_layer_shell::set_layer(&win, gtk_layer_shell::Layer::Background);
    for edge in [
        gtk_layer_shell::Edge::Top,
        gtk_layer_shell::Edge::Right,
        gtk_layer_shell::Edge::Left,
        gtk_layer_shell::Edge::Bottom,
    ] {
        gtk_layer_shell::set_anchor(&win, edge, true);
    }
    gtk_layer_shell::set_exclusive_zone(&win, -1);
    gtk_layer_shell::set_keyboard_interactivity(&win, false);

    let ui = Ui::new(&win, app, path)?;
    win.show_all();
    Ok((win, ui))
}

fn rebuild_windows(app: &Application, st: &mut Wallpapers) {
    for (_, win, _) in st.items.drain(..) {
        win.close();
    }

    let Some(display) = gdk::Display::default() else {
        eprintln!("Нет gdk::Display");
        return;
    };

    for i in 0..display.n_monitors() {
        if let Some(m) = display.monitor(i) {
            add_monitor(app, st, m);
        }
    }
}

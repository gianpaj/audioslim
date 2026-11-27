use gpui_kit::component::Theme;
use gpui_kit::*;

use audioslim::app::AudioSlim;

actions!(audioslim, [Quit, Hide, HideOthers, ShowAll]);

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            audioslim::theme::install(cx);
            install_menus(cx);

            // A single-window utility: closing the window quits.
            cx.on_window_closed(|cx, _| cx.quit()).detach();

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("AudioSlim".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(900.), px(700.)),
                    cx,
                ))),
                window_min_size: Some(size(px(520.), px(480.))),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                window
                    .observe_window_appearance(|window, cx| {
                        Theme::sync_system_appearance(Some(window), cx)
                    })
                    .detach();
                cx.new(|cx| AudioSlim::new(window, cx))
            })
            .expect("failed to open the AudioSlim window");

            cx.activate(true);
        });
}

/// The standard macOS application menu, with Cmd+Q to quit.
fn install_menus(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());

    cx.set_menus([Menu {
        name: "AudioSlim".into(),
        items: vec![
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide AudioSlim", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit AudioSlim", Quit),
        ],
        disabled: false,
    }]);
}

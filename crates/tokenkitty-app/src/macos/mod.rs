//! The macOS app: the cat that walks on the Dock, its windows and the menu bar icon.
//!
//! The state lives in thread-locals, as on Windows. AppKit may draw or call a delegate in the
//! middle of almost any call, so nothing here talks to AppKit while the state is borrowed. Only
//! painting does, because it calls nothing back.
mod canvas;
mod customize;
pub mod http;
mod popup;
mod providers;
mod system;
mod welcome;

use crate::CliArgs;
use crate::agy::{Action, Issue};
use crate::collectors::{
    antigravity_snapshot_path, app_data_dir, collect_local, import_antigravity_file, now_unix_secs,
};
use crate::customize::{CustomizeResult, WINDOW_WIDTH, window_height};
use crate::monitor::{Monitor, Page, initial_settings};
use crate::pet::{
    can_show_popup, hit_area, popup_cat, scruff_anchored_origin, should_hide_for_fullscreen,
    tray_tooltip,
};
use crate::popup::POPUP_WIDTH;
use crate::provider_page::{BACK, CLOSE, CONNECT, CONTINUE, STOP};
use crate::welcome::head_screen_x;
use block2::RcBlock;
use canvas::{Handlers, Mouse, Panel};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSButton, NSColorPanel,
    NSControl, NSControlStateValueOff, NSControlStateValueOn, NSControlTextEditingDelegate,
    NSEvent, NSEventModifierFlags, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar,
    NSStatusItem, NSTextFieldDelegate, NSTextView, NSVariableStatusItemLength, NSWindow,
    NSWindowDelegate,
};
use objc2_core_graphics::CGEvent;
use objc2_foundation::{
    NSActivityOptions, NSDistributedNotificationCenter, NSNotification, NSObject, NSObjectProtocol,
    NSProcessInfo, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer, ns_string,
};
use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;
use system::Desk;
use tokenkitty_core::behavior::{CatActor, CatState, TaskbarRail, compute_popup_origin, dock_rail};
use tokenkitty_core::breed::CatCoat;
use tokenkitty_core::config::{AntigravityMode, AppConfig, sanitize_cat_name};
use tokenkitty_core::sprite::{FACE_SIZE, SPRITE_SIZE, SpriteFrame, SpriteId};
use tokenkitty_core::usage::{Provider, UsageSnapshot};

const TICK_SECS: f64 = 0.06;
const REFRESH_SECS: f64 = 180.0;
/// Ticks between two looks at full screen apps, the screens and the Dock.
const LOOK_AROUND_TICKS: u8 = 8;
/// Sent by `--import-antigravity` to the copy of the app that is already open.
const IMPORTED: &str = "io.github.enzobonomi01.tokenkitty.imported";

/// The primary button is down on the cat.
struct Press {
    start: (i32, i32),
    dragging: bool,
}

struct App {
    demo: bool,
    config_path: PathBuf,
    config: AppConfig,
    desk: Desk,
    rail: TaskbarRail,
    actor: CatActor,
    snapshot: UsageSnapshot,
    /// What the popup, the menu bar tooltip and the cat's mood show.
    display_snapshot: UsageSnapshot,
    frame: SpriteFrame,
    /// Pixels that count as "on the cat". A sitting cat keeps its standing silhouette too, so the
    /// pointer that made it sit stays on it.
    hit_frame: SpriteFrame,
    drawn: (CatCoat, SpriteId, bool),
    monitor: Monitor,
    last_setup_progress: Option<String>,
    /// First-run balloon still pending (until "Entendi", ✕ or "Me dar um nome").
    welcome_active: bool,
    /// First-run provider setup that waits because the app started behind a full screen app.
    setup_pending: bool,
    /// First run: looking for installed providers before deciding between setup and popup.
    first_detect: bool,
    /// A "connected" popup that arrived while the editor was open; shown once it closes.
    popup_deferred: bool,
    popup_pinned: bool,
    hover_grace_ticks: u8,
    /// The cat's window lets clicks through to what is behind it.
    click_through: bool,
    press: Option<Press>,
    look_around_countdown: u8,
    hidden_for_fullscreen: bool,
}

impl App {
    fn compute_display_snapshot(&self) -> UsageSnapshot {
        if self.demo {
            self.snapshot.clone()
        } else {
            self.snapshot
                .for_display(self.config.providers.unwrap_or_default())
        }
    }

    fn save_config(&self) {
        if !self.demo {
            let _ = self.config.save_to(&self.config_path);
        }
    }

    /// Renders the cat's current pose. `false` when it is already the one on screen.
    fn update_frame(&mut self) -> bool {
        let coat = self.config.coat();
        let sprite = self.actor.current_sprite(self.display_snapshot.tiredness());
        let flip = self.actor.flip_horizontal();
        if self.drawn == (coat, sprite, flip) {
            return false;
        }
        self.drawn = (coat, sprite, flip);
        self.frame = SpriteFrame::render(coat, sprite, flip);
        self.hit_frame = hit_area(&self.frame, coat, sprite, flip);
        true
    }

    fn choose_rail(&mut self) {
        self.rail = dock_rail(self.actor.x, self.desk.dock, self.desk.floor);
    }

    /// Follows the pointer once it moved far enough to be a drag.
    fn drag_to(&mut self, (x, y): (i32, i32)) -> bool {
        let Some(press) = &mut self.press else {
            return false;
        };
        let (dx, dy) = (x - press.start.0, y - press.start.1);
        if !press.dragging && (dx.abs() >= 4 || dy.abs() >= 4) {
            press.dragging = true;
            self.popup_pinned = false;
            self.actor.grab_by_scruff();
        }
        if !press.dragging {
            return false;
        }
        // Moving may turn the cat around, which mirrors where it is held.
        let (left, top) = scruff_anchored_origin(x, y, self.actor.flip_horizontal());
        self.actor.drag_to(left, top);
        (self.actor.x, self.actor.y) = scruff_anchored_origin(x, y, self.actor.flip_horizontal());
        true
    }
}

struct Ui {
    cat: Panel,
    status: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static UI: OnceCell<Ui> = const { OnceCell::new() };
    static DELEGATE: OnceCell<Retained<Delegate>> = const { OnceCell::new() };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with_borrow_mut(|app| app.as_mut().map(f))
}

fn with_ui<R>(f: impl FnOnce(&Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.get().map(f))
}

/// The object that answers menus, buttons and the color picker.
fn delegate() -> Option<Retained<Delegate>> {
    DELEGATE.with(|d| d.get().cloned())
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and Delegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CliArgs]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            start(self);
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &NSNotification) {
            with_app(|a| a.monitor.shutdown());
        }
    }

    unsafe impl NSMenuDelegate for Delegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            fill_menu(self, menu);
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _window: &NSWindow) -> bool {
            setup_action(CLOSE);
            false
        }
    }

    unsafe impl NSControlTextEditingDelegate for Delegate {
        #[unsafe(method(controlTextDidChange:))]
        fn text_did_change(&self, _notification: &NSNotification) {
            customize::fields_changed();
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn text_command(&self, _control: &NSControl, _text: &NSTextView, command: Sel) -> bool {
            let save = command == sel!(insertNewline:);
            let close = command == sel!(cancelOperation:);
            if save {
                customize::save();
            } else if close {
                customize::close();
            }
            save || close
        }
    }

    unsafe impl NSTextFieldDelegate for Delegate {}

    impl Delegate {
        #[unsafe(method(togglePopup:))]
        fn toggle_popup(&self, _sender: Option<&AnyObject>) {
            let show = !popup::is_visible();
            let allowed = with_app(|a| {
                let allowed = can_show_popup(a.hidden_for_fullscreen);
                a.popup_pinned = show && allowed;
                a.popup_pinned
            });
            if allowed == Some(true) {
                show_popup();
            } else {
                popup::hide();
            }
        }

        #[unsafe(method(refresh:))]
        fn refresh_now(&self, _sender: Option<&AnyObject>) {
            refresh();
        }

        #[unsafe(method(openSetup:))]
        fn open_setup(&self, _sender: Option<&AnyObject>) {
            open_setup();
        }

        #[unsafe(method(importQuota:))]
        fn import_quota(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let Some(file) = system::pick_json_file(mtm, "Importar cota do Antigravity") else {
                return;
            };
            match import_antigravity_file(&file, &antigravity_snapshot_path()) {
                Ok(_) => apply_import(),
                Err(err) => system::warn(
                    mtm,
                    "Não foi possível importar a cota do Antigravity",
                    &err.to_string(),
                ),
            }
        }

        #[unsafe(method(toggleFullscreen:))]
        fn toggle_fullscreen(&self, _sender: Option<&AnyObject>) {
            with_app(|a| {
                a.config.hide_on_fullscreen = !a.config.hide_on_fullscreen;
                a.save_config();
            });
            follow_spaces();
            update_fullscreen();
        }

        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _sender: Option<&AnyObject>) {
            let Some(on) = with_app(|a| !a.config.auto_start) else {
                return;
            };
            match system::open_at_login(on) {
                Ok(()) => {
                    with_app(|a| {
                        a.config.auto_start = on;
                        a.save_config();
                    });
                }
                Err(err) => system::warn(
                    self.mtm(),
                    "Não foi possível mudar a abertura ao iniciar sessão",
                    &err,
                ),
            }
        }

        #[unsafe(method(setupAction:))]
        fn setup_button(&self, button: &NSButton) {
            setup_action(button.tag() as u32);
        }

        #[unsafe(method(colorPicked:))]
        fn color_picked(&self, picker: &NSColorPanel) {
            customize::color_picked(picker);
        }

        #[unsafe(method(imported:))]
        fn imported(&self, _notification: &NSNotification) {
            let config = AppConfig::load_from(&app_data_dir().join("config.json"));
            if config
                .providers
                .is_some_and(|p| p.antigravity == AntigravityMode::Manual)
            {
                apply_import();
            }
        }
    }
);

pub fn run_app(cli: CliArgs) {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    if !cli.demo && cli.exit_after_ms.is_none() && system::already_running() {
        return;
    }
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.setMainMenu(Some(&main_menu(mtm)));
    let this = Delegate::alloc(mtm).set_ivars(cli);
    // SAFETY: NSObject's plain initializer.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|d| {
        let _ = d.set(delegate);
    });
    app.run();
}

/// Tells the app that is already running to use the imported quota.
pub fn announce_import() {
    // SAFETY: no object or user info that could have the wrong type.
    unsafe {
        NSDistributedNotificationCenter::defaultCenter()
            .postNotificationName_object_userInfo_deliverImmediately(
                &NSString::from_str(IMPORTED),
                None,
                None,
                true,
            );
    }
}

fn start(delegate: &Delegate) {
    let mtm = delegate.mtm();
    let opts = delegate.ivars();
    let config_path = app_data_dir().join("config.json");
    let mut config = AppConfig::load_from(&config_path);
    let first_setup = !opts.demo && config.providers.is_none();
    if first_setup {
        let used_before = config_path.is_file() || antigravity_snapshot_path().is_file();
        config.providers = Some(initial_settings(used_before));
    }
    if let Some(breed) = opts.breed {
        config.set_coat(CatCoat::Breed(breed));
    }
    if let Some(color) = opts.color {
        config.set_coat(CatCoat::Custom(color));
    }
    if let Some(name) = &opts.name {
        config.cat_name = sanitize_cat_name(name);
    }
    if !opts.demo && config.auto_start {
        // The app may have been moved since the last time.
        let _ = system::open_at_login(true);
    }

    let providers = config.providers.unwrap_or_default();
    let snapshot = if opts.demo {
        UsageSnapshot::demo_figma(now_unix_secs())
    } else {
        UsageSnapshot::loading(providers)
    };
    let desk = system::desk(mtm).unwrap_or(system::NO_SCREEN);
    let middle = desk.dock.unwrap_or(desk.floor);
    let x = opts
        .cat_x
        .or(config.last_x)
        .unwrap_or(middle.left + middle.width() / 2);
    let rail = dock_rail(x, desk.dock, desk.floor);
    let mut actor = CatActor::on_rail(rail, x);
    if opts.show_popup {
        actor.state = CatState::Idle;
    }
    let mut monitor = Monitor::default();
    if !opts.demo {
        monitor.refresh(providers);
    }
    let coat = config.coat();
    let frame = SpriteFrame::render(coat, SpriteId::IdleNormal, false);
    let mut app = App {
        demo: opts.demo,
        welcome_active: opts.welcome || (!opts.demo && !config.onboarding_done),
        display_snapshot: snapshot.clone(),
        hit_frame: frame.clone(),
        frame,
        drawn: (coat, SpriteId::IdleNormal, false),
        config_path,
        config,
        desk,
        rail,
        actor,
        snapshot,
        monitor,
        last_setup_progress: None,
        setup_pending: false,
        first_detect: first_setup,
        popup_deferred: false,
        popup_pinned: opts.show_popup,
        hover_grace_ticks: 0,
        click_through: false,
        press: None,
        look_around_countdown: LOOK_AROUND_TICKS,
        hidden_for_fullscreen: false,
    };
    app.display_snapshot = app.compute_display_snapshot();
    app.update_frame();
    let shown = (app.display_snapshot.clone(), popup_cat(&app.config));
    APP.set(Some(app));

    let title = if opts.demo {
        "TokenKitty Demo"
    } else {
        "TokenKitty"
    };
    let cat = Panel::new(
        mtm,
        title,
        false,
        Handlers {
            draw: draw_cat,
            mouse: cat_mouse,
        },
    );
    cat.window.setHasShadow(false);
    cat.window.setIgnoresMouseEvents(false);
    let menu = NSMenu::new(mtm);
    menu.setDelegate(Some(ProtocolObject::from_ref(delegate)));
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    status.setMenu(Some(&menu));
    UI.with(|ui| {
        let _ = ui.set(Ui { cat, status, menu });
    });
    popup::create(mtm, shown.0, shown.1, !opts.demo);
    welcome::create(mtm);
    customize::create(delegate);
    if !opts.demo {
        providers::create(delegate);
        // SAFETY: the observer answers `imported:` and lives as long as the app.
        unsafe {
            NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object(
                delegate,
                sel!(imported:),
                Some(&NSString::from_str(IMPORTED)),
                None,
            );
        }
        every(REFRESH_SECS, true, refresh);
    }
    follow_spaces();
    update_status_item();

    present_cat();
    with_ui(|ui| ui.cat.window.orderFrontRegardless());
    update_fullscreen();
    if !first_setup {
        if opts.show_popup {
            show_popup();
        }
        if opts.customize {
            open_editor();
        }
    }

    // Without this, macOS slows the timers of an app whose windows are all covered.
    std::mem::forget(
        NSProcessInfo::processInfo().beginActivityWithOptions_reason(
            NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
            ns_string!("The cat walks and watches for full screen apps"),
        ),
    );
    every(TICK_SECS, true, tick);
    if let Some(ms) = opts.exit_after_ms {
        every(f64::from(ms) / 1000.0, false, quit);
    }
}

/// Calls `f` on the main thread, also while a menu or an alert is open.
fn every(secs: f64, repeats: bool, f: fn()) {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| autoreleasepool(|_| f()));
    // SAFETY: the main run loop calls the block on the main thread, where it was made.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(secs, repeats, &block);
        // Lets macOS wake up once for several timers, which saves battery.
        timer.setTolerance(secs / 10.0);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
}

fn quit() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).terminate(None);
    }
}

/// Never shown, because the app has no menu bar of its own, but its shortcuts work in our windows.
fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let menus: [&[(&str, Sel, &str)]; 2] = [
        &[
            ("Fechar", sel!(performClose:), "w"),
            ("Sair", sel!(terminate:), "q"),
        ],
        &[
            ("Desfazer", sel!(undo:), "z"),
            ("Refazer", sel!(redo:), "Z"),
            ("Recortar", sel!(cut:), "x"),
            ("Copiar", sel!(copy:), "c"),
            ("Colar", sel!(paste:), "v"),
            ("Selecionar Tudo", sel!(selectAll:), "a"),
        ],
    ];
    for items in menus {
        let menu = NSMenu::new(mtm);
        for (title, action, key) in items {
            // SAFETY: standard AppKit actions, sent to whoever has the focus.
            unsafe {
                menu.addItemWithTitle_action_keyEquivalent(
                    &NSString::from_str(title),
                    Some(*action),
                    &NSString::from_str(key),
                );
            }
        }
        let item = NSMenuItem::new(mtm);
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
    }
    bar
}

fn fill_menu(delegate: &Delegate, menu: &NSMenu) {
    let Some((demo, hide, login)) =
        with_app(|a| (a.demo, a.config.hide_on_fullscreen, a.config.auto_start))
    else {
        return;
    };
    let mtm = delegate.mtm();
    let add = |menu: &NSMenu, title: &str, action: Option<Sel>| {
        // SAFETY: the app delegate answers all these actions and lives as long as the app.
        unsafe {
            let item = menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                action,
                ns_string!(""),
            );
            item.setTarget(Some(delegate));
            item
        }
    };
    let check = |item: Retained<NSMenuItem>, on: bool| {
        item.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
    };
    menu.removeAllItems();
    let popup = if popup::is_visible() {
        "Ocultar limites"
    } else {
        "Mostrar limites"
    };
    add(menu, popup, Some(sel!(togglePopup:)));
    if !demo {
        add(menu, "Atualizar limites agora", Some(sel!(refresh:)));
        add(menu, "Gerenciar provedores…", Some(sel!(openSetup:)));
        let advanced = NSMenu::new(mtm);
        add(
            &advanced,
            "Importar cota do Antigravity (.json)…",
            Some(sel!(importQuota:)),
        );
        add(menu, "Avançado", None).setSubmenu(Some(&advanced));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    check(
        add(menu, "Ocultar em tela cheia", Some(sel!(toggleFullscreen:))),
        hide,
    );
    if !demo {
        check(
            add(menu, "Abrir ao iniciar sessão", Some(sel!(toggleLogin:))),
            login,
        );
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // SAFETY: a standard action of the application object.
    unsafe {
        menu.addItemWithTitle_action_keyEquivalent(
            ns_string!("Sair"),
            Some(sel!(terminate:)),
            ns_string!(""),
        );
    }
}

fn update_status_item() {
    let Some((coat, tooltip)) = with_app(|a| {
        (
            a.config.coat(),
            tray_tooltip(&a.config, &a.display_snapshot),
        )
    }) else {
        return;
    };
    with_ui(|ui| {
        let Some(button) = ui.status.button(ui.cat.window.mtm()) else {
            return;
        };
        button.setToolTip(Some(&NSString::from_str(&tooltip)));
        if let Some(face) = canvas::bitmap(&SpriteFrame::face_pixels(coat), FACE_SIZE) {
            // Half a point per pixel: sharp on a Retina screen.
            let size = NSSize::new(FACE_SIZE as f64 / 2.0, FACE_SIZE as f64 / 2.0);
            let icon = NSImage::initWithSize(NSImage::alloc(), size);
            face.setSize(size);
            icon.addRepresentation(&face);
            button.setImage(Some(&icon));
        }
    });
}

fn follow_spaces() {
    let over_fullscreen = with_app(|a| a.demo || !a.config.hide_on_fullscreen) == Some(true);
    with_ui(|ui| ui.cat.follow_spaces(over_fullscreen));
    popup::follow_spaces(over_fullscreen);
    welcome::follow_spaces(over_fullscreen);
    customize::follow_spaces(over_fullscreen);
}

fn draw_cat() {
    APP.with_borrow(|app| {
        if let Some(a) = app {
            canvas::pixels(a.frame.pixels(), SPRITE_SIZE, 0.0, 0.0, 1.0);
        }
    });
}

/// Puts the cat's window where the cat is and draws its current pose.
fn present_cat() {
    if let Some((x, y)) = with_app(|a| (a.actor.x, a.actor.y)) {
        with_ui(|ui| {
            ui.cat.place(x, y, SPRITE_SIZE as i32, SPRITE_SIZE as i32);
            ui.cat.redraw();
        });
    }
}

/// Where the event happened, which the pointer may have left since.
fn event_point(event: &NSEvent) -> Option<(i32, i32)> {
    let p = CGEvent::location(Some(&*event.CGEvent()?));
    Some((p.x.round() as i32, p.y.round() as i32))
}

fn cat_mouse(kind: Mouse, x: f32, y: f32, event: &NSEvent) {
    let control = NSEventModifierFlags::Control;
    let on_cat = with_app(|a| a.hit_frame.hit_test(x as i32, y as i32)) == Some(true);
    match kind {
        Mouse::Down | Mouse::Menu if !on_cat => {}
        Mouse::Down if !event.modifierFlags().contains(control) => {
            let Some(start) = event_point(event) else {
                return;
            };
            with_app(|a| {
                a.press = Some(Press {
                    start,
                    dragging: false,
                });
            });
        }
        Mouse::Down | Mouse::Menu => {
            if let Some(menu) = with_ui(|ui| ui.menu.clone()) {
                let at = NSEvent::mouseLocation();
                menu.popUpMenuPositioningItem_atLocation_inView(None, at, None);
            }
        }
        Mouse::Drag => {
            let Some(at) = event_point(event) else {
                return;
            };
            let dragged = with_app(|a| {
                let dragged = a.drag_to(at);
                a.update_frame();
                dragged
            });
            if dragged == Some(true) {
                popup::hide();
                welcome::hide();
                present_cat();
            }
        }
        Mouse::Up => release_cat(event_point(event)),
        Mouse::Move | Mouse::Leave => {}
    }
}

/// Ends a press on the cat: it was a drag that drops it, or a click that pets it.
fn release_cat(at: Option<(i32, i32)>) {
    let released = with_app(|a| {
        if let Some(at) = at {
            a.drag_to(at);
        }
        let press = a.press.take()?;
        if press.dragging {
            a.choose_rail();
            a.actor.release_from_scruff(a.rail);
            a.config.last_x = Some(a.actor.x);
            a.save_config();
        } else {
            a.actor.pet();
        }
        a.update_frame();
        Some(())
    });
    if released.flatten().is_some() {
        present_cat();
    }
}

fn tick() {
    poll_jobs();
    let due = with_app(|a| {
        if a.press.is_some() {
            return false;
        }
        a.look_around_countdown -= 1;
        if a.look_around_countdown == 0 {
            a.look_around_countdown = LOOK_AROUND_TICKS;
        }
        a.look_around_countdown == LOOK_AROUND_TICKS
    });
    if due == Some(true) {
        update_fullscreen();
        update_desk();
    }
    animate();
}

/// Hides the cat behind full screen apps and brings it back after them.
fn update_fullscreen() {
    let Some(covered) = with_ui(|ui| system::fullscreen_app(&ui.cat.window)) else {
        return;
    };
    let Some((hide, changed, setup)) = with_app(|a| {
        let hide = should_hide_for_fullscreen(a.demo, a.config.hide_on_fullscreen, covered);
        let changed = std::mem::replace(&mut a.hidden_for_fullscreen, hide) != hide;
        if hide {
            a.popup_pinned = false;
            a.popup_deferred = false;
        }
        (hide, changed, !hide && a.setup_pending)
    }) else {
        return;
    };
    if changed {
        if hide {
            popup::hide();
            welcome::hide();
        }
        // The window stays open, because it also tells which space the user is in.
        with_ui(|ui| {
            ui.cat.window.setAlphaValue(if hide { 0.0 } else { 1.0 });
            ui.cat.window.setIgnoresMouseEvents(hide);
        });
        with_app(|a| a.click_through = hide);
    }
    if setup {
        open_setup();
    }
}

/// Follows the Dock when it grows, moves or hides, and the screen when it changes.
fn update_desk() {
    let Some(desk) = MainThreadMarker::new().and_then(system::desk) else {
        return;
    };
    let moved = with_app(|a| {
        if a.desk == desk || a.hidden_for_fullscreen {
            return false;
        }
        a.desk = desk;
        a.choose_rail();
        if a.actor.state != CatState::Falling {
            a.actor.x = a.rail.clamp_x(a.actor.x);
            a.actor.y = a.rail.cat_y();
        }
        true
    });
    if moved == Some(true) {
        present_cat();
        if popup::is_visible() {
            show_popup();
        }
    }
}

fn animate() {
    if with_app(|a| a.press.is_some()) == Some(true) {
        // Safety net for a release that never reached the window.
        if NSEvent::pressedMouseButtons() & 1 == 0 {
            release_cat(None);
        }
        return;
    }
    let editor_open = customize::is_open();
    if editor_open {
        customize::update_focus();
    }
    let popup_visible = popup::is_visible();
    let setup_open = providers::is_visible();
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let pointer = NSEvent::mouseLocation();
    let pointer = (
        pointer.x.floor() as i32,
        (system::main_screen_height(mtm) - pointer.y).floor() as i32,
    );
    let popup_hover = popup::is_under(pointer);

    let next = with_app(|a| {
        if a.hidden_for_fullscreen {
            return None;
        }
        let (x, y) = (pointer.0 - a.actor.x, pointer.1 - a.actor.y);
        let over_cat = a.hit_frame.hit_test(x, y);
        // Only the empty pixels let clicks through. The window takes them again as soon as the
        // pointer leaves, so a click on the cat counts no matter how fast it comes.
        let size = 0..SPRITE_SIZE as i32;
        let through = !over_cat && size.contains(&x) && size.contains(&y);
        let clicks =
            (std::mem::replace(&mut a.click_through, through) != through).then_some(through);
        // While the editor is open the popup stays closed, because it would cover it.
        let hovering = !editor_open && (over_cat || popup_hover || a.popup_pinned);
        let popup_shown = if editor_open {
            false
        } else if a.popup_deferred {
            a.popup_deferred = false;
            a.hover_grace_ticks = 75;
            true
        } else if hovering {
            // ~480ms to cross the gap between the cat and the popup.
            a.hover_grace_ticks = 8;
            true
        } else {
            a.hover_grace_ticks = a.hover_grace_ticks.saturating_sub(1);
            popup_visible && a.hover_grace_ticks > 0
        };

        let before = (a.actor.x, a.actor.y);
        // The cat sits still while the welcome balloon points at it.
        a.actor.tick(
            a.rail,
            a.display_snapshot.tiredness(),
            hovering || a.welcome_active,
        );
        let redraw = a.update_frame();
        let moved = (a.actor.x, a.actor.y) != before;
        // The balloon yields to the popup, the editor and the provider setup, then comes back.
        let balloon = (a.welcome_active
            && !popup_shown
            && !editor_open
            && !setup_open
            && !a.setup_pending
            && !a.first_detect)
            .then(|| {
                let head = head_screen_x(a.actor.x, a.actor.flip_horizontal());
                (head, a.actor.y, a.desk.work)
            });
        Some((clicks, redraw || moved, popup_shown, balloon))
    });
    let Some((clicks, changed, popup_shown, balloon)) = next.flatten() else {
        return;
    };
    if let Some(through) = clicks {
        with_ui(|ui| ui.cat.window.setIgnoresMouseEvents(through));
    }
    if changed {
        present_cat();
    }
    if popup_shown && !popup_visible {
        show_popup();
    } else if !popup_shown && popup_visible {
        popup::hide();
    }
    match balloon {
        Some((head, top, work)) => welcome::show(head, top, work),
        None => welcome::hide(),
    }
}

fn show_popup() {
    // The popup would cover the editor. Once it closes, the tick shows the popup again on hover,
    // pin or a deferred "connected" result.
    if customize::is_open() {
        return;
    }
    let height = popup::height();
    let origin = with_app(|a| {
        can_show_popup(a.hidden_for_fullscreen)
            .then(|| compute_popup_origin(a.actor.x, a.actor.y, POPUP_WIDTH, height, a.desk.work))
    });
    if let Some((x, y)) = origin.flatten() {
        popup::show_at(x, y);
    }
}

/// Opens "Personalizar gatinho" right above the cat.
fn open_editor() {
    let Some((name, coat, origin)) = with_app(|a| {
        a.popup_pinned = false;
        let coat = a.config.coat();
        let height = window_height(matches!(coat, CatCoat::Custom(_)));
        let origin = compute_popup_origin(a.actor.x, a.actor.y, WINDOW_WIDTH, height, a.desk.work);
        (a.config.cat_name.clone(), coat, origin)
    }) else {
        return;
    };
    popup::hide();
    welcome::hide();
    customize::open(&name, coat, origin);
}

/// Applies what was saved in the editor to the cat, the menu bar, the popup and the config.
fn apply_customization(result: CustomizeResult) {
    let cat = with_app(|a| {
        a.config.cat_name = result.name;
        a.config.set_coat(result.coat);
        a.save_config();
        a.update_frame();
        popup_cat(&a.config)
    });
    if let Some(cat) = cat {
        popup::set_cat(cat);
    }
    present_cat();
    update_status_item();
}

/// Marks the first-run balloon as seen and optionally goes on to the editor.
fn finish_welcome(name_it: bool) {
    with_app(|a| {
        a.welcome_active = false;
        a.config.onboarding_done = true;
        a.save_config();
    });
    welcome::hide();
    if name_it {
        open_editor();
    }
}

fn refresh() {
    with_app(|a| {
        if !a.demo {
            a.monitor.refresh(a.config.providers.unwrap_or_default());
        }
    });
    if providers::is_visible() {
        render_setup();
    }
}

fn render_setup() {
    let data = with_app(|a| {
        a.last_setup_progress = a.monitor.progress();
        (
            a.config.providers.unwrap_or_default(),
            a.snapshot.clone(),
            a.monitor.page.clone(),
            Provider::ALL.map(|p| a.monitor.is_refreshing(p)),
            a.last_setup_progress.clone(),
        )
    });
    if let Some((settings, snapshot, page, refreshing, progress)) = data {
        providers::render(settings, &snapshot, &page, refreshing, progress.as_deref());
    }
}

fn open_setup() {
    with_app(|a| {
        a.popup_pinned = false;
        a.popup_deferred = false;
        a.setup_pending = false;
    });
    popup::hide();
    welcome::hide();
    render_setup();
    providers::show();
}

fn setup_action(id: u32) {
    if !providers::is_visible() {
        return;
    }
    let close = with_app(|a| {
        match (id, &a.monitor.page) {
            (CLOSE, _) => {
                a.monitor.cancel();
                a.save_config();
                return true;
            }
            (BACK, _) => a.monitor.cancel(),
            (CONTINUE, Page::Prompt(p, issue, failed)) => {
                let action = match issue {
                    Issue::Install => Action::Install,
                    Issue::Login | Issue::OtherAccount => Action::Login,
                    Issue::Retry(_) => *failed,
                };
                a.monitor.connect(*p, action);
            }
            (_, Page::List) => {
                let base = if id >= STOP { STOP } else { CONNECT };
                let Some(&p) = Provider::ALL.get((id - base) as usize) else {
                    return false;
                };
                if base == STOP && a.config.providers.unwrap_or_default().enabled(p) {
                    a.monitor
                        .disconnect(p, &mut a.config, &a.config_path, &mut a.snapshot);
                } else {
                    a.monitor.connect(p, Action::Read);
                }
            }
            _ => {}
        }
        false
    });
    if close == Some(true) {
        providers::hide();
    } else {
        publish(false);
    }
}

fn poll_jobs() {
    let setup_open = providers::is_visible();
    let Some((result, progressed, first_run)) = with_app(|a| {
        let result = a
            .monitor
            .poll(&mut a.config, &a.config_path, &mut a.snapshot);
        let progressed = setup_open && a.monitor.progress() != a.last_setup_progress;
        // First run: ask only for what detection did not find; else show what it found.
        let mut first_run = None;
        if a.first_detect && !a.monitor.detecting() {
            a.first_detect = false;
            let settings = a.config.providers.unwrap_or_default();
            let missing = Provider::ALL.into_iter().any(|p| !settings.enabled(p));
            if a.hidden_for_fullscreen {
                a.setup_pending = missing;
            } else {
                first_run = Some(missing);
            }
        }
        (result, progressed, first_run)
    }) else {
        return;
    };
    if let Some(connected) = result {
        publish(connected);
    } else if progressed {
        render_setup();
    }
    match first_run {
        Some(true) => open_setup(),
        Some(false) => publish(true),
        None => {}
    }
}

/// Shows new limits everywhere. A provider that just connected also opens the popup.
fn publish(connected: bool) {
    let editor_open = customize::is_open();
    let Some(snapshot) = with_app(|a| {
        a.display_snapshot = a.compute_display_snapshot();
        if connected {
            a.hover_grace_ticks = 75;
            a.popup_deferred = editor_open && can_show_popup(a.hidden_for_fullscreen);
        }
        a.display_snapshot.clone()
    }) else {
        return;
    };
    update_status_item();
    popup::set_snapshot(snapshot);
    if connected {
        providers::hide();
    } else if providers::is_visible() {
        render_setup();
    }
    if connected || popup::is_visible() {
        show_popup();
    }
}

fn apply_import() {
    let usage = collect_local(Provider::Antigravity);
    if usage.metrics.is_empty() {
        return;
    }
    let accepted = with_app(|a| {
        a.monitor.cancel();
        a.monitor
            .accept(usage, true, &mut a.config, &a.config_path, &mut a.snapshot)
    }) == Some(true);
    if !accepted {
        open_setup();
    }
    publish(accepted);
}

//! "Personalizar gatinho". Same layout as on Windows, drawn with AppKit.
use super::canvas::{self, Handlers, Mouse, Panel, Weight, fill, pixels, stroke, text};
use super::welcome::ACCENT_HOVER;
use crate::customize::{
    CLOSE_BUTTON, CUSTOM_TILE, CustomizeResult, DEFAULT_CUSTOM_COLOR, HEX_BOX, Hit, NAME_BOX,
    PICK_BUTTON, SWATCH, TILE_LABELS, TITLE_BAR_H, WINDOW_WIDTH, cancel_rect, coat_for_tile,
    hit_test, hue_color, resized_top, save_rect, tile_for_coat, tile_rect, window_height,
};
use crate::ui::palette;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSColorPanel, NSColorSpace, NSEvent, NSFloatingWindowLevel, NSFocusRingType, NSLineBreakMode,
    NSTextAlignment, NSTextField, NSTextInputClient, NSTextView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::cell::{OnceCell, RefCell};
use tokenkitty_core::breed::{CatCoat, Rgba, format_hex_color, parse_hex_color};
use tokenkitty_core::config::{DEFAULT_CAT_NAME, MAX_CAT_NAME_CHARS, sanitize_cat_name};
use tokenkitty_core::sprite::{FACE_SIZE, SPRITE_SIZE, SpriteFrame, SpriteId};

struct State {
    selected: usize,
    custom_color: Rgba,
    hex_valid: bool,
    focus: Option<Hit>,
    hover: Option<Hit>,
    /// Faces for the 8 tiles (tile 7 follows `custom_color`).
    faces: Vec<Vec<Rgba>>,
    preview: SpriteFrame,
}

impl State {
    fn is_custom(&self) -> bool {
        self.selected == CUSTOM_TILE
    }

    fn coat(&self) -> CatCoat {
        coat_for_tile(self.selected, self.custom_color)
    }

    fn refresh_preview(&mut self) {
        self.preview = SpriteFrame::render(self.coat(), SpriteId::IdleNormal, false);
    }
}

struct Window {
    panel: Panel,
    name: Retained<NSTextField>,
    hex: Retained<NSTextField>,
}

thread_local! {
    static WINDOW: OnceCell<Window> = const { OnceCell::new() };
    /// Set while the editor is open.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_window<R>(f: impl FnOnce(&Window) -> R) -> Option<R> {
    WINDOW.with(|w| w.get().map(f))
}

fn field(delegate: &super::Delegate, left: f64, top: f64, width: f64) -> Retained<NSTextField> {
    // The cell keeps 2 points free on each side of the text.
    let frame = NSRect::new(
        NSPoint::new(left - 2.0, top),
        NSSize::new(width + 4.0, 18.0),
    );
    let field = NSTextField::initWithFrame(NSTextField::alloc(delegate.mtm()), frame);
    field.setBordered(false);
    field.setBezeled(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setUsesSingleLineMode(true);
    field.setLineBreakMode(NSLineBreakMode::ByClipping);
    field.setFont(Some(&canvas::font((13.0, Weight::Regular))));
    field.setTextColor(Some(&canvas::color(palette::TEXT_PRIMARY)));
    // SAFETY: the delegate lives as long as the app.
    unsafe { field.setDelegate(Some(ProtocolObject::from_ref(delegate))) };
    field
}

pub fn create(delegate: &super::Delegate) {
    WINDOW.with(|w| {
        w.get_or_init(|| {
            let handlers = Handlers { draw, mouse };
            let panel = Panel::new(delegate.mtm(), "Personalizar gatinho", true, handlers);
            panel.window.setHasShadow(true);
            let name = field(delegate, 27.0, 246.0, 250.0);
            let hex = field(delegate, 71.0, 477.0, 100.0);
            panel.canvas.addSubview(&name);
            panel.canvas.addSubview(&hex);
            // SAFETY: both fields live as long as the window.
            unsafe {
                name.setNextKeyView(Some(&hex));
                hex.setNextKeyView(Some(&name));
            }
            Window { panel, name, hex }
        });
    });
}

pub fn follow_spaces(over_fullscreen: bool) {
    with_window(|w| w.panel.follow_spaces(over_fullscreen));
    if let Some(mtm) = MainThreadMarker::new()
        && NSColorPanel::sharedColorPanelExists(mtm)
    {
        picker_follows_editor(&NSColorPanel::sharedColorPanel(mtm));
    }
}

/// On every desktop the editor is on, and over full screen apps when the editor is.
fn picker_follows_editor(picker: &NSColorPanel) {
    if let Some(spaces) = with_window(|w| w.panel.window.collectionBehavior()) {
        picker.setCollectionBehavior(spaces);
    }
}

pub fn is_open() -> bool {
    STATE.with_borrow(Option::is_some)
}

/// Opens the editor with its top-left at `origin`, or focuses it when already open.
pub fn open(name: &str, coat: CatCoat, origin: (i32, i32)) {
    if !is_open() {
        let selected = tile_for_coat(coat);
        let custom_color = match coat {
            CatCoat::Custom(c) => c,
            CatCoat::Breed(_) => DEFAULT_CUSTOM_COLOR,
        };
        let faces = (0..TILE_LABELS.len())
            .map(|i| SpriteFrame::face_pixels(coat_for_tile(i, custom_color)))
            .collect();
        STATE.set(Some(State {
            selected,
            custom_color,
            hex_valid: true,
            focus: Some(Hit::NameInput),
            hover: None,
            faces,
            preview: SpriteFrame::render(coat, SpriteId::IdleNormal, false),
        }));
        let custom = selected == CUSTOM_TILE;
        with_window(|w| {
            w.name.setStringValue(&NSString::from_str(name));
            w.hex
                .setStringValue(&NSString::from_str(&format_hex_color(custom_color)));
            w.hex.setHidden(!custom);
            w.panel
                .place(origin.0, origin.1, WINDOW_WIDTH, window_height(custom));
            w.panel.redraw();
        });
    }
    with_window(|w| {
        w.panel.window.makeKeyAndOrderFront(None);
        w.panel.window.invalidateShadow();
        w.panel.window.makeFirstResponder(Some(&w.name));
    });
}

pub fn close() {
    if STATE.take().is_some() {
        with_window(|w| {
            let mtm = w.panel.window.mtm();
            if NSColorPanel::sharedColorPanelExists(mtm) {
                NSColorPanel::sharedColorPanel(mtm).orderOut(None);
            }
            w.panel.window.orderOut(None);
        });
    }
}

pub fn save() {
    let Some(coat) = STATE.with_borrow(|s| s.as_ref().map(State::coat)) else {
        return;
    };
    let name = with_window(|w| w.name.stringValue().to_string()).unwrap_or_default();
    close();
    super::apply_customization(CustomizeResult {
        name: sanitize_cat_name(&name),
        coat,
    });
}

/// Reads both fields after the user typed, or after the color picker changed the hex one.
pub fn fields_changed() {
    let hex = with_window(|w| {
        limit_name(&w.name);
        w.hex.stringValue().to_string()
    });
    let color = hex.as_deref().and_then(parse_hex_color);
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.hex_valid = color.is_some();
            if let Some(color) = color {
                s.custom_color = color;
                s.faces[CUSTOM_TILE] = SpriteFrame::face_pixels(CatCoat::Custom(color));
                s.refresh_preview();
            }
        }
    });
    with_window(|w| w.panel.redraw());
}

fn limit_name(field: &NSTextField) {
    let name = field.stringValue().to_string();
    let Some(editor) = field
        .currentEditor()
        .and_then(|e| e.downcast::<NSTextView>().ok())
    else {
        return;
    };
    // An accent still waiting for its letter is part of the text and must not be cut.
    if name.chars().count() > MAX_CAT_NAME_CHARS && !editor.hasMarkedText() {
        let caret = editor.selectedRange();
        let short: String = name.chars().take(MAX_CAT_NAME_CHARS).collect();
        let short = NSString::from_str(&short);
        field.setStringValue(&short);
        if caret.location <= short.length() {
            editor.setSelectedRange(caret);
        }
    }
}

/// Follows the keyboard focus, which AppKit moves between the fields on its own.
pub fn update_focus() {
    let focus = with_window(|w| {
        if w.name.currentEditor().is_some() {
            Some(Hit::NameInput)
        } else {
            w.hex.currentEditor().map(|_| Hit::HexInput)
        }
    })
    .flatten();
    let changed = STATE.with_borrow_mut(|s| {
        s.as_mut()
            .is_some_and(|s| std::mem::replace(&mut s.focus, focus) != focus)
    });
    if changed {
        with_window(|w| w.panel.redraw());
    }
}

fn select_tile(tile: usize) {
    let custom = STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        let was_custom = s.is_custom();
        s.selected = tile;
        s.refresh_preview();
        Some((was_custom, s.is_custom()))
    });
    let Some((was_custom, custom)) = custom else {
        return;
    };
    with_window(|w| {
        w.panel.redraw();
        if was_custom != custom {
            let (left, top) = w.panel.origin();
            let top = resized_top(top, was_custom, custom);
            w.hex.setHidden(!custom);
            w.panel
                .place(left, top, WINDOW_WIDTH, window_height(custom));
            w.panel.window.invalidateShadow();
            let field = if custom { &w.hex } else { &w.name };
            w.panel.window.makeFirstResponder(Some(field));
        }
    });
}

fn pick_color() {
    let Some(color) = STATE.with_borrow(|s| s.as_ref().map(|s| s.custom_color)) else {
        return;
    };
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let picker = NSColorPanel::sharedColorPanel(mtm);
    picker.setShowsAlpha(false);
    picker.setContinuous(true);
    picker.setHidesOnDeactivate(false);
    picker.setLevel(NSFloatingWindowLevel + 1);
    picker_follows_editor(&picker);
    picker.setColor(&canvas::color(color));
    // SAFETY: the app delegate answers `colorPicked:` and lives as long as the app.
    unsafe {
        picker.setTarget(super::delegate().as_deref().map(|d| d.as_super().as_ref()));
        picker.setAction(Some(sel!(colorPicked:)));
    }
    picker.makeKeyAndOrderFront(None);
}

pub fn color_picked(picker: &NSColorPanel) {
    let Some(color) = picker
        .color()
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
    else {
        return;
    };
    let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let picked = Rgba::rgb(
        part(color.redComponent()),
        part(color.greenComponent()),
        part(color.blueComponent()),
    );
    if is_open() {
        with_window(|w| {
            w.hex
                .setStringValue(&NSString::from_str(&format_hex_color(picked)));
        });
        fields_changed();
    }
}

fn mouse(kind: Mouse, x: f32, y: f32, event: &NSEvent) {
    let Some(hit) = STATE.with_borrow(|s| s.as_ref().map(|s| hit_test(x, y, s.is_custom()))) else {
        return;
    };
    match kind {
        Mouse::Move | Mouse::Leave => {
            let hover = hit.filter(|_| kind == Mouse::Move);
            canvas::hand_cursor(hover.is_some_and(Hit::is_button));
            let changed = STATE.with_borrow_mut(|s| {
                s.as_mut()
                    .is_some_and(|s| std::mem::replace(&mut s.hover, hover) != hover)
            });
            if changed {
                with_window(|w| w.panel.redraw());
            }
        }
        Mouse::Down if y < TITLE_BAR_H && hit != Some(Hit::Close) => {
            with_window(|w| w.panel.window.performWindowDragWithEvent(event));
        }
        Mouse::Up => match hit {
            Some(Hit::Close | Hit::Cancel) => close(),
            Some(Hit::Save) => save(),
            Some(Hit::Tile(i)) => select_tile(i),
            Some(Hit::PickColor) => pick_color(),
            Some(Hit::NameInput) => {
                with_window(|w| w.panel.window.makeFirstResponder(Some(&w.name)));
            }
            Some(Hit::HexInput) => {
                with_window(|w| w.panel.window.makeFirstResponder(Some(&w.hex)));
            }
            None => {}
        },
        Mouse::Down | Mouse::Drag | Mouse::Menu => {}
    }
}

fn draw() {
    let name = with_window(|w| w.name.stringValue().to_string()).unwrap_or_default();
    STATE.with_borrow(|s| {
        if let Some(s) = s {
            draw_state(s, &name);
        }
    });
}

fn draw_state(s: &State, name: &str) {
    let left = NSTextAlignment::Left;
    let center = NSTextAlignment::Center;
    let medium = |size| (size, Weight::Medium);
    let semibold = |size| (size, Weight::Semibold);
    let hovered = |hit| s.hover == Some(hit);
    let custom = s.is_custom();
    let frame = [0.0, 0.0, WINDOW_WIDTH as f32, window_height(custom) as f32];
    fill(palette::SURFACE, frame, 12.0);
    stroke(palette::BORDER, frame, 12.0, 1.0);

    text(
        "Personalizar gatinho",
        semibold(14.0),
        left,
        palette::TEXT_PRIMARY,
        [17.0, 15.0, 300.0, 36.0],
    );
    let close_color = if hovered(Hit::Close) {
        palette::TEXT_PRIMARY
    } else {
        palette::TEXT_MUTED
    };
    text(
        "\u{2715}",
        (13.0, Weight::Regular),
        center,
        close_color,
        [CLOSE_BUTTON[0], 15.5, CLOSE_BUTTON[2], 34.0],
    );

    // Preview: dark desk, a strip to stand on, the cat at 2x and its name tag.
    let strip = Rgba::rgb(0x2a, 0x2b, 0x31);
    fill(palette::SURFACE_SUNKEN, [17.0, 50.0, 345.0, 200.0], 10.0);
    fill(strip, [17.0, 180.0, 345.0, 200.0], 10.0);
    fill(strip, [17.0, 180.0, 345.0, 190.0], 0.0);
    pixels(s.preview.pixels(), SPRITE_SIZE, 117.0, 54.0, 2.0);
    let shown_name = match sanitize_cat_name(name) {
        clean if clean.is_empty() => DEFAULT_CAT_NAME.to_owned(),
        clean => clean,
    };
    let tag_width = canvas::text_width(&shown_name, medium(11.0)) + 16.0;
    let tag_left = 253.0_f32.min(337.0 - tag_width).max(25.0);
    let tag = [tag_left, 80.0, tag_left + tag_width, 99.0];
    fill(palette::CHIP, tag, 6.0);
    let tag_text = [tag_left + 8.0, 81.5, tag[2], 98.0];
    text(
        &shown_name,
        medium(11.0),
        left,
        palette::TEXT_BODY,
        tag_text,
    );

    let label = |s, top: f32| {
        let at = [17.0, top, 200.0, top + 17.0];
        text(s, medium(12.0), left, palette::TEXT_MUTED, at);
    };
    let border = |field| {
        if s.focus == Some(field) {
            palette::ACCENT
        } else {
            palette::INPUT_BORDER
        }
    };
    label("Nome", 214.0);
    fill(palette::SURFACE_SUNKEN, NAME_BOX, 8.0);
    stroke(border(Hit::NameInput), NAME_BOX, 8.0, 1.0);
    text(
        &format!("{}/{MAX_CAT_NAME_CHARS}", name.chars().count()),
        (11.0, Weight::Regular),
        NSTextAlignment::Right,
        palette::TEXT_MUTED,
        [280.0, 247.0, 335.0, 264.0],
    );

    label("Cor", 287.0);
    for (i, label) in TILE_LABELS.iter().enumerate() {
        let r = tile_rect(i);
        let selected = i == s.selected;
        let background = if selected {
            palette::TILE_SELECTED
        } else if hovered(Hit::Tile(i)) {
            Rgba::rgb(0x31, 0x33, 0x3a)
        } else {
            palette::TILE
        };
        fill(background, r, 10.0);
        if selected {
            stroke(palette::ACCENT, r, 10.0, 2.0);
        }
        let (face_x, face_y) = (r[0] + 24.0, r[1] + 10.0);
        if i == CUSTOM_TILE && !custom {
            draw_hue_wheel(face_x + 14.0, face_y + 14.0, 14.0);
        } else {
            pixels(&s.faces[i], FACE_SIZE, face_x, face_y, 1.0);
        }
        let color = if selected {
            palette::TEXT_PRIMARY
        } else {
            palette::TEXT_CHIP
        };
        let at = [r[0], r[1] + 43.0, r[2], r[1] + 60.0];
        text(label, medium(11.0), center, color, at);
    }

    let button = |r: [f32; 4], label, weight, color, background| {
        fill(background, r, 8.0);
        let at = [r[0], r[1] + 7.5, r[2], r[3]];
        text(label, (12.0, weight), center, color, at);
    };
    let chip = |hit| {
        if hovered(hit) {
            palette::CHIP_HOVER
        } else {
            palette::CHIP
        }
    };
    if custom {
        fill(s.custom_color, SWATCH, 8.0);
        stroke(palette::INPUT_BORDER, SWATCH, 8.0, 1.0);
        fill(palette::SURFACE_SUNKEN, HEX_BOX, 8.0);
        let hex_border = if s.hex_valid {
            border(Hit::HexInput)
        } else {
            palette::DANGER
        };
        stroke(hex_border, HEX_BOX, 8.0, 1.0);
        button(
            PICK_BUTTON,
            "Escolher no seletor…",
            Weight::Medium,
            palette::TEXT_BODY,
            chip(Hit::PickColor),
        );
    }
    button(
        cancel_rect(custom),
        "Cancelar",
        Weight::Medium,
        palette::TEXT_BODY,
        chip(Hit::Cancel),
    );
    let save = if hovered(Hit::Save) {
        ACCENT_HOVER
    } else {
        palette::ACCENT
    };
    button(
        save_rect(custom),
        "Salvar",
        Weight::Semibold,
        palette::WHITE,
        save,
    );
}

/// Stands for "Outra cor" until a custom color is chosen.
fn draw_hue_wheel(x: f32, y: f32, radius: f32) {
    const SLICES: usize = 36;
    for i in 0..SLICES {
        let edge = |i: f32| {
            let angle = i / SLICES as f32 * std::f32::consts::TAU;
            (x + radius * angle.cos(), y + radius * angle.sin())
        };
        canvas::color(hue_color(i as f32 / SLICES as f32)).set();
        canvas::path(&[(x, y), edge(i as f32), edge(i as f32 + 1.05)]).fill();
    }
}

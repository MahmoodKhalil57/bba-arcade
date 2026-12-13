//! bba-ui: game UI in Bevy, the arcade way. HUDs, menus and world overlays without HTML.
//!
//! - [`Theme`]: fonts (Lilita One for headlines, Nunito for text; both OFL, embedded) and a [`Palette`].
//! - [`markup`] + [`Rich`]: styled text from short HTML-like strings (`"<kbd>@grab</kbd>Grab <b>log</b>"`). In a
//!   `<kbd>`, `@name` becomes the key bound to that bba-input control, so hints follow the player's bindings.
//! - [`widgets`]: panels, bars, buttons ([`widgets::Clicked`]), text fields, rings and arcs ([`arc`]), and the
//!   `press <id>` / `type <id> <text>` commands so tests can drive menus.
//! - [`overlay`]: what `bba_web` sends, drawn: toasts, floating numbers, world labels, speech bubbles, name tags.
//! - [`fx`]: full-screen fades, damage flashes, tints.
//! - [`menu`]: the pause menu (Esc) with settings: display, audio, controls and key rebinding.
//! - [`FrameStats`]: fps, and whether frames have been smooth for a while (WebGL2 can stall compiling shaders).
//!
//! Add [`UiPlugin`] after Bevy's default plugins (bba-app does it for you).
pub mod arc;
pub mod fx;
pub mod markup;
pub mod menu;
pub mod overlay;
pub mod widgets;

use bevy::prelude::*;
use bevy::text::{FontSize, FontWeight};

pub use markup::css_color;

/// the arcade's default colours (warm wood and ink; games can replace the [`Theme`]'s palette)
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub panel: Color,
    pub line: Color,
    pub text: Color,
    pub sub: Color,
    pub gold: Color,
    pub bad: Color,
    pub good: Color,
    pub wood: Color,
    pub wood_dark: Color,
    pub ink: Color,
    pub card: Color,
}
impl Default for Palette {
    fn default() -> Self {
        Palette {
            panel: Color::srgba(0.094, 0.063, 0.035, 0.78),
            line: Color::srgba(1.0, 0.863, 0.667, 0.18),
            text: Color::srgb_u8(0xff, 0xf4, 0xe4),
            sub: Color::srgb_u8(0xe8, 0xd2, 0xb4),
            gold: Color::srgb_u8(0xff, 0xd2, 0x5a),
            bad: Color::srgb_u8(0xff, 0x6a, 0x4d),
            good: Color::srgb_u8(0x7f, 0xd3, 0x6b),
            wood: Color::srgb_u8(0xd0, 0x8a, 0x44),
            wood_dark: Color::srgb_u8(0x8a, 0x5a, 0x2b),
            ink: Color::srgb_u8(0x1d, 0x14, 0x0c),
            card: Color::srgba(0.118, 0.078, 0.043, 0.9),
        }
    }
}

/// fonts + palette
#[derive(Resource, Clone)]
pub struct Theme { pub display: Handle<Font>, pub body: Handle<Font>, pub c: Palette }

/// which face a text uses
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Face { Display, #[default] Body, Bold }

impl Theme {
    /// a font of this theme at `size` px
    pub fn font(&self, face: Face, size: f32) -> TextFont {
        let (font, w) = match face { Face::Display => (&self.display, 400), Face::Body => (&self.body, 600), Face::Bold => (&self.body, 800) };
        TextFont { font: font.clone().into(), font_size: FontSize::Px(size), weight: FontWeight(w), ..default() }
    }
    /// a plain text bundle
    pub fn text(&self, s: impl Into<String>, face: Face, size: f32, color: Color) -> impl Bundle {
        (Text::new(s), self.font(face, size), TextColor(color))
    }
    /// a styled text bundle: set its [`Rich`] to change it
    pub fn rich(&self, s: impl Into<String>, face: Face, size: f32, color: Color) -> impl Bundle {
        (Text::new(""), self.font(face, size), TextColor(color), Rich(s.into()))
    }
    /// a panel: translucent box with a hairline border and round corners
    pub fn panel(&self) -> impl Bundle {
        (Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(14.0)), flex_direction: FlexDirection::Column, ..default() },
         BackgroundColor(self.c.panel), BorderColor::all(self.c.line))
    }
}

/// text written in [`markup`]; the spans are rebuilt whenever it changes (use `set_if_neq` to avoid churn)
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(Text)]
pub struct Rich(pub String);

/// a span of [`Rich`] text with the animated rainbow style
#[derive(Component)]
pub struct Drip;

/// frame timing for the HUD and for "is the game ready yet": `smooth` counts frames in a row under 0.15 s,
/// `steady` frames in a row under 0.5 s (a slow machine that's still playable)
#[derive(Resource, Default)]
pub struct FrameStats { pub fps: f32, pub smooth: u32, pub steady: u32, n: u32, t: f32 }
impl FrameStats {
    /// frames have been smooth for a while, or steady for longer (shader compiles show up as multi-second frames)
    pub fn settled(&self) -> bool { self.smooth > 20 || self.steady > 30 }
}

pub struct UiPlugin;
impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        let (display, body) = {
            let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
            (fonts.add(Font::from_bytes(include_bytes!("../fonts/LilitaOne-Regular.ttf").to_vec())),
             fonts.add(Font::from_bytes(include_bytes!("../fonts/Nunito.ttf").to_vec())))
        };
        app.insert_resource(Theme { display, body, c: Palette::default() })
            .init_resource::<FrameStats>()
            .add_plugins((arc::ArcPlugin, widgets::WidgetsPlugin, overlay::OverlayPlugin, fx::FxPlugin, menu::MenuPlugin))
            .add_systems(PostUpdate, (rich, drip).chain().before(bevy::ui::UiSystems::Prepare))
            .add_systems(Update, frame_stats);
    }
}

fn frame_stats(time: Res<Time<Real>>, mut s: ResMut<FrameStats>) {
    let dt = time.delta_secs();
    s.smooth = if dt > 0.0 && dt < 0.15 { s.smooth.saturating_add(1) } else { 0 };
    s.steady = if dt > 0.0 && dt < 0.5 { s.steady.saturating_add(1) } else { 0 };
    s.n += 1; s.t += dt;
    if s.t >= 1.0 { s.fps = s.n as f32 / s.t; s.n = 0; s.t = 0.0; }
}

/// `@name` tokens in a key hint -> the keys bound to those controls; `@a@b@c` back to back joins them ("WASD")
fn key_hint(s: &str, keys: Option<&bba_input::Keymap>) -> String {
    let Some(k) = keys else { return s.to_string(); };
    s.split(' ').map(|w| match w.strip_prefix('@') {
        Some(ids) if !ids.is_empty() => ids.split('@').map(|id| k.name(id)).collect::<String>(),
        _ => w.to_string(),
    }).collect::<Vec<_>>().join(" ")
}

fn rich(mut cmd: Commands, theme: Res<Theme>, keys: Option<Res<bba_input::Keymap>>, q: Query<(Entity, Ref<Rich>, &TextFont, &TextColor)>) {
    // a rebind redraws every hint
    let rebound = keys.as_ref().is_some_and(|k| k.is_changed());
    for (e, r, base, col) in &q {
        if !r.is_changed() && !rebound { continue; }
        cmd.entity(e).despawn_related::<Children>().insert(Text::new(""));
        let size = match base.font_size { FontSize::Px(s) => s, _ => 16.0 };
        let base_face = if base.font == theme.display.clone().into() { Face::Display } else if base.weight.0 >= 700 { Face::Bold } else { Face::Body };
        for sp in markup::parse(&r.0) {
            let st = &sp.style;
            let face = if st.kbd || st.head { Face::Display } else if st.bold && base_face == Face::Body { Face::Bold } else { base_face };
            let sz = if st.head { size * 1.3 } else if st.small { size * 0.86 } else if st.kbd { size * 0.95 } else { size };
            let color = st.color.unwrap_or(if st.kbd { theme.c.wood } else if st.head { theme.c.gold } else if st.sub || st.small { theme.c.sub } else { col.0 });
            let mut font = theme.font(face, sz);
            if st.italic { font.style = bevy::text::FontStyle::Italic; }
            // key caps read as [E] followed by a gap
            let text = if st.kbd { format!("[{}] ", key_hint(sp.text.trim(), keys.as_deref())) } else { sp.text };
            let mut s = cmd.spawn((TextSpan::new(text), font, TextColor(color), ChildOf(e)));
            if st.drip { s.insert(Drip); }
        }
    }
}

fn drip(time: Res<Time>, mut q: Query<&mut TextColor, With<Drip>>) {
    let h = (time.elapsed_secs() * 180.0) % 360.0;
    for mut c in &mut q { c.0 = Color::hsl(h, 0.95, 0.68); }
}

/// a `Color` from `0xRRGGBB`
pub fn hex(c: u32) -> Color { Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8) }

/// absolute positioning shorthand: `at(Val::Px(16.0), Val::Px(16.0))` = left/top
pub fn at(left: Val, top: Val) -> Node { Node { position_type: PositionType::Absolute, left, top, ..default() } }

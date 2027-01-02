//! What each menu screen looks like (docs/STYLE.md, "Menus"). `rebuild` replaces the whole overlay
//! whenever `Ui` changes. Every page is a 1280x720 canvas as large as the window lets it be, over
//! the battlefield behind a scrim: a title with the way back at its left, cards, and the page's
//! actions along the bottom with the main one at the right. All rectangles below are in the
//! canvas's coordinates.

use bevy::text::LineHeight;

use g2_sim::{Fog, Superweapons, map::SPEEDS};

use super::*;
use crate::hud::{HudArt, Icon, thousands};
use crate::keys::Keys;
use crate::theme::{
    ACCENT, BAD, FAINT, Fonts, GOOD, HAIRLINE, MUTED, ON_ACCENT, RAISED, ROUND, ROUND_SMALL, SCRIM, SURFACE, TEXT,
    TRACK, WARN, veil,
};
use crate::thumbs::Key;

/// What a clickable element looks like and how it lights up under the cursor.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    /// The thing to press on a page: filled with the accent.
    Primary,
    Button,
    /// A button straight on the battlefield.
    Tile,
    /// A button without a box until the cursor is on it.
    Quiet,
    /// A field: what it holds, changed by a click.
    Cell,
    /// A list row; `on` is the selected one.
    Row {
        on: bool,
    },
}

impl Look {
    fn fill(self, hot: bool) -> Color {
        match self {
            Look::Primary if hot => ACCENT.lighter(0.08),
            Look::Primary => ACCENT,
            Look::Tile if hot => RAISED,
            Look::Tile => SURFACE.with_alpha(0.87),
            Look::Button if hot => veil(0.26),
            Look::Button => veil(0.15),
            Look::Quiet if hot => veil(0.2),
            Look::Cell if hot => veil(0.17),
            Look::Cell => veil(0.09),
            Look::Row { on: true } => ACCENT.with_alpha(if hot { 0.14 } else { 0.09 }),
            Look::Row { .. } if hot => veil(0.15),
            Look::Quiet | Look::Row { .. } => Color::NONE,
        }
    }

    fn edge(self, hot: bool) -> Color {
        match self {
            Look::Tile if hot => ACCENT,
            Look::Tile => HAIRLINE,
            Look::Button | Look::Cell if hot => veil(0.45),
            Look::Button | Look::Cell => veil(0.21),
            Look::Row { on: true } => ACCENT.with_alpha(0.4),
            _ => Color::NONE,
        }
    }

    fn ink(self) -> Color {
        if self == Look::Primary { ON_ACCENT } else { TEXT }
    }
}

/// The element under the cursor lights up.
pub(super) fn hover(
    mut buttons: Query<(&Look, &RelativeCursorPosition, &mut BackgroundColor, &mut BorderColor, Has<Focused>)>,
) {
    for (look, cur, mut bg, mut edge, focused) in &mut buttons {
        let over = cur.cursor_over();
        bg.set_if_neq(BackgroundColor(look.fill(over)));
        edge.set_if_neq(BorderColor::all(if focused { ACCENT } else { look.edge(over) }));
    }
}

/// The field whose list is open or which is typed in: its edge stays lit.
#[derive(Component)]
pub(super) struct Focused;

/// Type and scale for this rebuild.
struct Kit<'a> {
    fonts: Option<&'a Fonts>,
    art: Option<&'a HudArt>,
    server: Option<&'a AssetServer>,
    /// A decoded copy of the 2013 alpha is there: its general portraits show.
    alpha: bool,
    /// Fingers play (`touch.rs`): the help is theirs.
    touch: bool,
    fit: Fit,
}

/// How the canvas sits in the window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Fit {
    /// The canvas's height over the window's: 1, or less in a window narrower than 16:9.
    height: f32,
    /// A window as low as a phone's gets bigger type, else it is unreadable.
    small: bool,
}

impl Default for Fit {
    fn default() -> Self {
        Fit { height: 1.0, small: false }
    }
}

impl Fit {
    fn new(window: Vec2) -> Fit {
        if window.min_element() <= 0.0 {
            return Fit::default();
        }
        let height = (window.x / window.y * 9.0 / 16.0).min(1.0);
        // To a thousandth, so dragging a window's edge doesn't redraw the page for nothing.
        Fit { height: (height * 1000.0).round() / 1000.0, small: window.y < crate::hud::COMPACT }
    }
}

/// How much bigger type is on a phone.
const SMALL_TYPE: f32 = 1.22;

impl Kit<'_> {
    /// A length of the canvas.
    fn u(&self, v: f32) -> Val {
        Val::Vh(v / 7.2 * self.fit.height)
    }

    fn round(&self, v: f32) -> BorderRadius {
        BorderRadius::all(self.u(v))
    }

    fn text(&self, s: &str, size: f32, color: Color, bold: bool) -> impl Bundle {
        // Headings are big enough on a phone as they are.
        let size = if self.fit.small && size < 26.0 { size * SMALL_TYPE } else { size };
        let font = crate::theme::font(self.fonts, FontSize::Vh(size / 7.2 * self.fit.height), bold);
        (Text::new(s), font, TextColor(color))
    }

    /// An image from the import, or `None` without one.
    fn art(&self, rel: &str) -> Option<Handle<Image>> {
        let server = self.server.filter(|_| self.alpha)?;
        Some(crate::alpha_hud::image(server, rel))
    }

    /// One of the interface's signs, `size` square.
    fn sign(&self, c: &mut ChildSpawnerCommands, icon: Icon, size: f32, color: Color) {
        if let Some(art) = self.art {
            let node = Node { width: self.u(size), height: self.u(size), flex_shrink: 0.0, ..default() };
            c.spawn((node, ImageNode::new(art.icon(icon)).with_color(color)));
        }
    }
}

/// How far the picture of a random map is.
enum Making<'a> {
    Busy,
    Failed(&'a str),
    Done,
}

/// The picture of the map a page shows, and where its starts are on it.
pub(super) struct Preview {
    map: String,
    image: Option<Handle<Image>>,
    starts: Vec<Vec2>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rebuild(
    mut commands: Commands,
    ui: Res<Ui>,
    sim: Res<Sim>,
    profile: Res<Profile>,
    settings: Res<Settings>,
    maps: Option<Res<MapList>>,
    (fonts, art): (Option<Res<Fonts>>, Option<Res<HudArt>>),
    cache: Option<Res<crate::alpha::Cache>>,
    server: Option<Res<AssetServer>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut preview: Local<Option<Preview>>,
    (net, sketches): (Res<crate::lobby::Net>, Res<crate::sketch::Sketches>),
    touch: Option<Res<crate::touch::Touch>>,
    (window, headless, mut last): (Query<&Window>, Option<Res<crate::hud::HeadlessScreen>>, Local<Fit>),
    old: Query<Entity, With<MenuUi>>,
) {
    let screen = window.iter().next().map(Window::size).or(headless.map(|h| h.0));
    let fit = screen.map_or_else(Fit::default, Fit::new);
    let resized = std::mem::replace(&mut *last, fit) != fit;
    if !ui.is_changed()
        && !resized
        && !profile.is_changed()
        && !settings.is_changed()
        && !fonts.as_ref().is_some_and(|f| f.is_added())
        && !art.as_ref().is_some_and(|a| a.is_added())
    {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    // A running match shows the HUD alone: no overlay, no dimming.
    if ui.screen == Screen::Match && !ui.paused {
        return;
    }
    // The map preview is decoded once per map, not on every rebuild: the skirmish page's map,
    // the campaign page's picked mission's, or the network game's as offered.
    let shown = match ui.screen {
        Screen::Setup | Screen::NetGame => crate::sketch::shown_map(&ui, &net),
        Screen::Missions => Some(g2_rules::rules().mission(ui.mission).map.to_owned()),
        Screen::Challenge => Some(ui.battle().map(g2_rules::rules()).to_owned()),
        _ => None,
    };
    // A random map has to be made first, which happens elsewhere (`sketch.rs`).
    let drawn = shown.as_ref().filter(|m| crate::sketch::is_random(m));
    let drawn = drawn.map(|m| (sketches.of(m).cloned(), sketches.trouble(m).map(str::to_owned)));
    if let Some(map) = shown
        && drawn.is_none()
        && preview.as_ref().is_none_or(|p| p.map != map)
    {
        let image = crate::front::map_preview(&map).and_then(|img| images.as_mut().map(|i| i.add(img)));
        let picks = matches!(ui.screen, Screen::Setup | Screen::NetGame);
        let starts = if picks { crate::front::map_starts(&map) } else { Vec::new() };
        *preview = Some(Preview { map, image, starts });
    }
    let (map_image, spots) = match &drawn {
        Some((done, _)) => done.as_ref().map_or((None, &[][..]), |(image, starts)| (Some(image.clone()), starts)),
        None => (preview.as_ref().and_then(|p| p.image.clone()), preview.as_ref().map_or(&[][..], |p| &p.starts)),
    };
    let making = match &drawn {
        Some((None, None)) => Making::Busy,
        Some((_, Some(why))) => Making::Failed(why),
        _ => Making::Done,
    };
    let maps = maps.as_ref().map(|m| m.0.as_slice());
    let kit = Kit {
        fonts: fonts.as_deref(),
        art: art.as_deref(),
        server: server.as_deref(),
        alpha: cache.is_some(),
        touch: touch.is_some_and(|t| t.active),
        fit,
    };
    // The main menu lies at the left of the battlefield, dark behind it and clear beyond; every
    // other page needs the battlefield quiet.
    let main = ui.screen == Screen::Main;
    let mut root = commands.spawn((
        MenuUi,
        GlobalZIndex(10),
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: if main { JustifyContent::FlexStart } else { JustifyContent::Center },
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            ..default()
        },
    ));
    if main {
        root.insert(BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::new(SCRIM.with_alpha(0.95), percent(0)),
            ColorStop::new(SCRIM.with_alpha(0.9), percent(30)),
            ColorStop::new(SCRIM.with_alpha(0.0), percent(66)),
        ])));
    } else {
        let paused = ui.screen == Screen::Match;
        root.insert(BackgroundColor(match ui.screen {
            _ if paused => SCRIM.with_alpha(0.55),
            // The battlefield behind it is still coming together.
            Screen::Starting => SCRIM.with_alpha(1.0),
            _ => SCRIM,
        }));
    }
    root.with_children(|root| {
        root.spawn(Node { width: kit.u(1280.0), height: kit.u(720.0), flex_shrink: 0.0, ..default() }).with_children(
            |c| match ui.screen {
                Screen::Main => main_menu(c, &kit, &ui),
                Screen::Controls => controls(c, &kit, &settings.keys),
                Screen::Setup => setup(c, &kit, &ui, maps, (map_image, &making), spots),
                Screen::Match => pause(c, &kit, &sim, &ui),
                Screen::Files => files(c, &kit, &ui.files),
                Screen::Loading => match &*net {
                    crate::lobby::Net::Returning(r) => loading(c, &kit, r.stage(), r.percent()),
                    _ => loading(c, &kit, "Loading the saved game", ui.loading),
                },
                Screen::Starting => starting(c, &kit, &ui.starting),
                Screen::End => end_screen(c, &kit, &sim, &ui),
                Screen::Generals => generals(c, &kit, &ui),
                Screen::Options => options(c, &kit, &ui, &settings),
                Screen::Keys => keys(c, &kit, &ui, &settings.keys),
                Screen::Missions => missions(c, &kit, &ui, &profile, map_image),
                Screen::Challenge => challenge(c, &kit, &ui, &profile, map_image),
                Screen::Lobby => lobby(c, &kit, &ui, &net),
                Screen::NetGame => net_game(c, &kit, &ui, &net, maps, (map_image, &making), spots),
            },
        );
    });
}

// ---- parts --------------------------------------------------------------------------------------

/// A rectangle of the canvas, by its corners.
fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(x0 / 12.8),
        top: percent(y0 / 7.2),
        width: percent((x1 - x0) / 12.8),
        height: percent((y1 - y0) / 7.2),
        ..default()
    }
}

/// A card: what a page groups its things in.
fn card(c: &mut ChildSpawnerCommands, kit: &Kit, r: Node) {
    c.spawn((
        Node { border: UiRect::all(px(1)), border_radius: kit.round(ROUND), ..r },
        BackgroundColor(SURFACE),
        BorderColor::all(HAIRLINE),
    ));
}

/// Text in a rectangle, vertically centred; `centre` centres it across too.
fn label(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, r: Node, size: f32, color: Color, centre: bool) {
    let (across, lines) =
        if centre { (JustifyContent::Center, Justify::Center) } else { (JustifyContent::FlexStart, Justify::Left) };
    c.spawn(Node { align_items: AlignItems::Center, justify_content: across, ..r }).with_children(|t| {
        t.spawn((kit.text(s, size, color, false), TextLayout { justify: lines, ..default() }));
    });
}

/// The same in bold.
fn strong(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, r: Node, size: f32, color: Color) {
    c.spawn(Node { align_items: AlignItems::Center, ..r }).with_child(kit.text(s, size, color, true));
}

/// A column's or a field's name, small and quiet over what it names.
fn heading(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, r: Node) {
    label(c, kit, s, r, 14.0, MUTED, false);
}

/// Wrapped text from the top of a rectangle, a paragraph an entry.
fn prose(c: &mut ChildSpawnerCommands, kit: &Kit, r: Node, lines: &[(&str, f32, Color, bool)]) {
    let column = Node { flex_direction: FlexDirection::Column, row_gap: kit.u(7.0), overflow: Overflow::clip(), ..r };
    c.spawn(column).with_children(|t| {
        for &(s, size, color, bold) in lines {
            t.spawn(kit.text(s, size, color, bold));
        }
    });
}

/// A page's title, with the way back at its left.
fn header(c: &mut ChildSpawnerCommands, kit: &Kit, title: &str, back: Act) {
    icon_button(c, kit, Icon::Left, back, rect(64.0, 34.0, 108.0, 78.0));
    strong(c, kit, title, rect(126.0, 34.0, 900.0, 78.0), 36.0, TEXT);
}

/// Places along the bottom of a page, counted from the right: the main action at 0.
fn action(slot: usize) -> Node {
    let right = 1216.0 - 206.0 * slot as f32;
    rect(right - 194.0, 648.0, right, 694.0)
}

/// Beside the actions: why something was refused, or a word on what is there.
fn footnote(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, color: Color) {
    label(c, kit, s, rect(64.0, 648.0, 780.0, 694.0), 15.0, color, false);
}

/// What every clickable element shares.
fn clickable(kit: &Kit, act: Act, look: Look, r: Node) -> impl Bundle {
    // Centred top to bottom, whichever way it lays out what it holds.
    let align = if r.flex_direction == FlexDirection::Column { AlignItems::FlexStart } else { AlignItems::Center };
    (
        Btn(act),
        look,
        RelativeCursorPosition::default(),
        Node { border: UiRect::all(px(1)), border_radius: kit.round(ROUND_SMALL), align_items: align, ..r },
        BackgroundColor(look.fill(false)),
        BorderColor::all(look.edge(false)),
    )
}

/// A clickable rectangle: `hover` lights it, a click queues its `Act`.
fn button(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, act: Act, look: Look, r: Node, size: f32) {
    let row = matches!(look, Look::Row { .. } | Look::Quiet);
    let node = Node {
        justify_content: if row { JustifyContent::FlexStart } else { JustifyContent::Center },
        padding: UiRect::horizontal(kit.u(if look == Look::Quiet {
            18.0
        } else if row {
            12.0
        } else {
            6.0
        })),
        overflow: Overflow::clip(),
        ..r
    };
    c.spawn(clickable(kit, act, look, node)).with_child((
        kit.text(s, size, look.ink(), !matches!(look, Look::Row { .. })),
        TextLayout::default().with_no_wrap(),
    ));
}

fn icon_button(c: &mut ChildSpawnerCommands, kit: &Kit, icon: Icon, act: Act, r: Node) {
    let node = Node { justify_content: JustifyContent::Center, ..r };
    c.spawn(clickable(kit, act, Look::Button, node)).with_children(|b| kit.sign(b, icon, 18.0, TEXT));
}

/// A row of an open combo list. While a list is open it takes the click alone (`interact`): a
/// click anywhere else only closes it, so a list over other cells never presses them too.
#[derive(Component)]
pub(super) struct ListRow;

/// A field with a list: its value and the arrow; a click opens the list of `choices` under it
/// (over it, near the bottom of the page), the value lit, and a click on a choice picks it.
/// `at` is the field's rectangle.
#[allow(clippy::too_many_arguments)]
fn combo(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    ui: &Ui,
    value: &str,
    which: Combo,
    choices: Vec<Choice>,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
) {
    let open = ui.combo == Some(which);
    let node = Node {
        padding: UiRect::horizontal(kit.u(12.0)),
        justify_content: JustifyContent::SpaceBetween,
        ..rect(x0, y0, x1, y1)
    };
    let mut cell = c.spawn(clickable(kit, Act::Combo(Some(which)), Look::Cell, node));
    if open {
        cell.insert(Focused);
    }
    cell.with_children(|b| {
        b.spawn((kit.text(value, 15.0, TEXT, false), TextLayout::default().with_no_wrap()));
        kit.sign(b, if open { Icon::Up } else { Icon::Down }, 13.0, MUTED);
    });
    if open {
        let choices = choices.into_iter().map(|c| (c, None)).collect();
        list(c, kit, choices, (x0, y0, x1, y1));
    }
}

/// The open list of a field at `(x0, y0, x1, y1)`; a choice may show a colour before its label.
fn list(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    choices: Vec<(Choice, Option<Color>)>,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
) {
    // A fingertip needs taller rows, as far as the longest list still fits the canvas.
    let most = if kit.touch { 40.0 } else { 29.0 };
    let row = ((700.0 - 10.0) / choices.len() as f32).min(most);
    // At least wide enough for the longest choice ("Global Liberation Army", a general with
    // its faction tag), kept on the canvas.
    const WIDE: f32 = 230.0;
    let h = row * choices.len() as f32 + 10.0;
    let top = if y1 + 4.0 + h <= 712.0 { y1 + 4.0 } else { (y0 - 4.0 - h).max(8.0) };
    let right = (x0 + (x1 - x0).max(WIDE)).min(1272.0);
    let left = (right - (x1 - x0).max(WIDE)).max(8.0);
    c.spawn((
        GlobalZIndex(20),
        Node {
            border: UiRect::all(px(1)),
            border_radius: kit.round(ROUND_SMALL + 2.0),
            padding: UiRect::all(kit.u(4.0)),
            flex_direction: FlexDirection::Column,
            ..rect(left, top, right, top + h)
        },
        BackgroundColor(RAISED),
        BorderColor::all(veil(0.3)),
    ))
    .with_children(|list| {
        for ((label, act, on), colour) in choices {
            let node = Node {
                height: kit.u(row),
                flex_shrink: 1.0,
                padding: UiRect::horizontal(kit.u(10.0)),
                column_gap: kit.u(10.0),
                overflow: Overflow::clip(),
                ..default()
            };
            list.spawn((clickable(kit, act, Look::Row { on }, node), ListRow)).with_children(|r| {
                if let Some(colour) = colour {
                    let node = Node { width: kit.u(26.0), height: kit.u(17.0), flex_shrink: 0.0, ..default() };
                    swatch(r, kit, colour, node);
                }
                let name = Node { flex_grow: 1.0, ..default() };
                r.spawn(name).with_child((kit.text(&label, 15.0, TEXT, false), TextLayout::default().with_no_wrap()));
                if on {
                    kit.sign(r, Icon::Check, 14.0, ACCENT);
                }
            });
        }
    });
}

/// A setting that is on or off, with its box; without an act it only shows which.
fn checkbox(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, on: bool, act: Option<Act>, r: Node) {
    let node = Node { padding: UiRect::horizontal(kit.u(10.0)), column_gap: kit.u(10.0), ..r };
    let mut cell = match act {
        Some(act) => c.spawn(clickable(kit, act, Look::Cell, node)),
        None => c.spawn(Node { align_items: AlignItems::Center, ..node }),
    };
    cell.with_children(|b| {
        let tick = Node {
            width: kit.u(18.0),
            height: kit.u(18.0),
            flex_shrink: 0.0,
            border: UiRect::all(px(1)),
            border_radius: kit.round(4.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        };
        let edge = if on { ACCENT } else { veil(0.4) };
        b.spawn((tick, BorderColor::all(edge))).with_children(|t| {
            if on {
                kit.sign(t, Icon::Check, 12.0, ACCENT);
            }
        });
        b.spawn((kit.text(s, 15.0, TEXT, false), TextLayout::default().with_no_wrap()));
    });
}

/// The names of `models::TEAM_PALETTE`.
const COLOURS: [&str; 8] = ["Teal", "Red", "Sand", "Green", "Purple", "Orange", "White", "Blue"];

/// A row's colour: a click opens the ones nobody else picked. `shown` is the one it has, if that is
/// known before the match; without `act` it only shows.
#[allow(clippy::too_many_arguments)]
fn colour_cell(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    ui: &Ui,
    row: usize,
    shown: Option<usize>,
    picks: &[Option<u8>],
    act: Option<fn(usize, Option<u8>) -> Act>,
    at: (f32, f32, f32, f32),
) {
    let r = rect(at.0, at.1 + 4.5, at.2, at.3 - 4.5);
    let colour = shown.map_or(TRACK, |i| crate::models::TEAM_PALETTE[i]);
    let Some(act) = act else {
        return swatch(c, kit, colour, r);
    };
    let mut cell = c.spawn((
        Btn(Act::Combo(Some(Combo::Colour(row)))),
        RelativeCursorPosition::default(),
        Node {
            border_radius: kit.round(6.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..r
        },
        BackgroundColor(colour),
    ));
    if shown.is_none() {
        cell.with_child(kit.text("?", 15.0, MUTED, true));
    }
    if ui.combo != Some(Combo::Colour(row)) {
        return;
    }
    let now = picks[row];
    let mut choices = vec![(("By side".to_owned(), act(row, None), now.is_none()), None)];
    for (i, name) in COLOURS.iter().enumerate() {
        let pick = Some(i as u8);
        if now == pick || !picks.contains(&pick) {
            choices.push(((name.to_string(), act(row, pick), now == pick), Some(crate::models::TEAM_PALETTE[i])));
        }
    }
    list(c, kit, choices, at);
}

/// The starts a row may be given: a drawn one, and those nobody else picked.
fn start_choices(row: usize, picks: &[Option<u8>], starts: usize, act: fn(usize, Option<u8>) -> Act) -> Vec<Choice> {
    let now = picks[row];
    let free = (0..starts as u8).map(Some).filter(|s| *s == now || !picks.contains(s));
    std::iter::once(None).chain(free).map(|s| (start_name(s), act(row, s), s == now)).collect()
}

fn start_name(start: Option<u8>) -> String {
    start.map_or("Random".to_owned(), |s| (s + 1).to_string())
}

/// The map's picture with its starts on it, numbered: a click on a free one takes it for row `own`,
/// one on the own lets it go. Those taken have their player's colour.
#[allow(clippy::too_many_arguments)]
fn start_map(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    preview: Option<Handle<Image>>,
    spots: &[Vec2],
    picks: &[Option<u8>],
    colours: &[Option<usize>],
    own: usize,
    act: fn(usize, Option<u8>) -> Act,
) {
    let (x0, y0, size, r) = (924.0, 116.0, 220.0, 11.0);
    picture(c, kit, preview, rect(x0, y0, x0 + size, y0 + size));
    for (i, spot) in spots.iter().enumerate() {
        let start = Some(i as u8);
        let within = |v: f32| (v * size).clamp(r, size - r);
        let (x, y) = (x0 + within(spot.x), y0 + within(spot.y));
        let round = Node {
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::MAX,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..rect(x - r, y - r, x + r, y + r)
        };
        let number = kit.text(&(i + 1).to_string(), 13.0, TEXT, true);
        let holder = picks.iter().position(|p| *p == start);
        let mut mark = match holder {
            Some(row) => {
                let colour = colours[row].map_or(RAISED, |k| crate::models::TEAM_PALETTE[k]);
                let edge = if row == own { ACCENT } else { veil(0.6) };
                c.spawn((Node { border: UiRect::all(px(2)), ..round }, BackgroundColor(colour), BorderColor::all(edge)))
            }
            None => c.spawn((round, Look::Tile, BackgroundColor(SURFACE), BorderColor::all(HAIRLINE))),
        };
        mark.with_child((number, crate::theme::shadow()));
        if holder.is_none() || holder == Some(own) {
            let pick = start.filter(|_| holder.is_none());
            mark.insert((Btn(act(own, pick)), RelativeCursorPosition::default()));
        }
    }
}

/// The acts that set the money and the options.
type Edit = (fn(i64) -> Act, fn(MatchOptions) -> Act);

/// What the rules card sets, and with which acts; without them it only shows.
struct Terms {
    credits: i64,
    options: MatchOptions,
    /// Of a skirmish alone.
    seed: Option<u64>,
    /// Of a game online alone: Onslaught together.
    coop: Option<bool>,
    /// Somebody plays the side outages matter to, or may yet draw it.
    aoc: bool,
    edit: Option<Edit>,
}

/// The rules of the match: two rows of fields along the bottom left of a setup page.
fn terms(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, t: &Terms) {
    card(c, kit, rect(64.0, 474.0, 836.0, 628.0));
    let o = t.options;
    let cash = |c: i64| format!("${}", thousands(c));
    let weapons = |s: Superweapons| match s {
        Superweapons::Any => "Any number",
        Superweapons::One => "One a player",
        Superweapons::None => "None",
    };
    let fogs = |f: Fog| match f {
        Fog::On => "On",
        Fog::Explored => "On, map known",
        Fog::Off => "Off",
    };
    let speeds = |s: u8| match s {
        50 => "Slowest (50%)",
        75 => "Slow (75%)",
        100 => "Normal",
        125 => "Fast (125%)",
        150 => "Faster (150%)",
        _ => "Fastest (200%)",
    };
    let mut cells: Vec<(&str, String, Combo, Vec<Choice>, &str)> = Vec::new();
    let (credits, options) = t.edit.unwrap_or((Act::SetCredits, Act::SetOptions));
    cells.push((
        "Starting money",
        cash(t.credits),
        Combo::Credits,
        CREDITS.iter().map(|&k| (cash(k), credits(k), k == t.credits)).collect(),
        "What everyone has to spend when the match begins.",
    ));
    cells.push((
        "Fog of war",
        fogs(o.fog).to_owned(),
        Combo::Fog,
        Fog::ALL.map(|fog| (fogs(fog).to_owned(), options(MatchOptions { fog, ..o }), fog == o.fog)).into(),
        "On: the map is black until you explore it, and enemies show only where you can see. On, map known: you know \
         the ground and its supplies from the start, enemies stay hidden. Off: you see everything.",
    ));
    let weapon = |s| (weapons(s).to_owned(), options(MatchOptions { superweapons: s, ..o }), s == o.superweapons);
    cells.push((
        "Superweapons",
        weapons(o.superweapons).to_owned(),
        Combo::Superweapons,
        Superweapons::ALL.map(weapon).into(),
        "How many buildings with a superweapon each player may have at a time, whichever kind they are.",
    ));
    cells.push((
        "Game speed",
        speeds(o.speed).to_owned(),
        Combo::Speed,
        SPEEDS.map(|speed| (speeds(speed).to_owned(), options(MatchOptions { speed, ..o }), speed == o.speed)).into(),
        "How fast time passes for everyone. On your own you can also pause and speed up during the match.",
    ));
    if let Some(seed) = t.seed {
        cells.push((
            "Seed",
            seed.to_string(),
            Combo::Seed,
            (1..=SEEDS).map(|s| (s.to_string(), Act::SetSeed(s), s == seed)).collect(),
            "What chance does during the match follows from this number. Another one makes the computers play \
             otherwise.",
        ));
    }
    if let Some(coop) = t.coop {
        let name = |m: bool| if m { "Onslaught together" } else { "Versus" }.to_owned();
        cells.push((
            "Mode",
            name(coop),
            Combo::NetMode,
            [false, true].map(|m| (name(m), Act::NetMode(m), m == coop)).into(),
            "Versus: destroy every enemy base building; defences don't count. Players on one team win together. \
             Onslaught together: everyone on one team against ten waves, the first at 2:30, then one every 75 seconds.",
        ));
    }
    let place = |i: usize| {
        let (x, y) = (88.0 + 246.0 * (i % 3) as f32, 484.0 + 68.0 * (i / 3) as f32);
        (x, y, x + 230.0, y + 56.0)
    };
    for (i, (name, value, which, choices, about)) in cells.into_iter().enumerate() {
        let (x0, y0, x1, y1) = place(i);
        heading(c, kit, name, rect(x0, y0, x1, y0 + 20.0));
        if t.edit.is_some() {
            combo(c, kit, ui, &value, which, choices, (x0, y0 + 22.0, x1, y1));
        } else {
            fixed(c, kit, &value, rect(x0, y0 + 22.0, x1, y1), TEXT);
        }
        tip(c, kit, about, (x0, y0, x1, y1));
    }
    if t.aoc {
        let (x0, y0, x1, y1) = place(5);
        let act = t.edit.map(|_| options(MatchOptions { outages: !o.outages, ..o }));
        checkbox(c, kit, "Skylink outages", o.outages, act, rect(x0, y0 + 22.0, x1, y1));
        let about = "The AntiOrcCoalition's drones hang for 12 s now and then, when their satellite link fails.";
        tip(c, kit, about, (x0, y0, x1, y1));
    }
}

/// The buttons over a setup page: computers for the free seats, more for all seats, and the way back
/// to the defaults. The corner right of them stays free: a browser has the soundtrack's bar there.
#[allow(clippy::too_many_arguments)]
fn quick_setup(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    ui: &Ui,
    free: bool,
    players: usize,
    coop: bool,
    act: fn(Quick) -> Act,
    reset: Act,
) {
    if free {
        let at = (324.0, 40.0, 480.0, 78.0);
        button(c, kit, "Add random AIs", act(Quick::Add(None)), Look::Button, rect(at.0, at.1, at.2, at.3), 15.0);
        tip(c, kit, "Puts a computer player on every free seat, each at a random level and with a random side.", at);
    }
    let mut choices: Vec<Choice> = Vec::new();
    let mut add = |s: String, q: Quick| choices.push((s, act(q), false));
    if free {
        for level in [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard] {
            add(format!("Fill up with {}s", ai_name(level)), Quick::Add(Some(level)));
        }
    }
    add("Remove the AIs".to_owned(), Quick::Clear);
    if !coop {
        for n in 2..=(players as u8 / 2).clamp(2, MAX_TEAMS) {
            add(format!("{n} teams"), Quick::Teams(Teams::Split(n)));
        }
        add("People against AIs".to_owned(), Quick::Teams(Teams::Computers));
        add("Everyone alone".to_owned(), Quick::Teams(Teams::Alone));
    }
    let at = (492.0, 40.0, 654.0, 78.0);
    combo(c, kit, ui, "All seats", Combo::Quick, choices, at);
    tip(c, kit, "Fills or clears the seats and makes the teams, for everyone at once.", at);
    let at = (666.0, 40.0, 836.0, 78.0);
    button(c, kit, "Reset to defaults", reset, Look::Button, rect(at.0, at.1, at.2, at.3), 15.0);
    tip(c, kit, "Puts the settings back to how they were at first. The map stays.", at);
}

/// What the columns of a setup page are, over them: name, from, to, and what it says of itself.
fn columns(c: &mut ChildSpawnerCommands, kit: &Kit, all: &[(&str, f32, f32, &str)]) {
    for &(name, x0, x1, about) in all {
        heading(c, kit, name, rect(x0, 108.0, x1, 134.0));
        tip(c, kit, about, (x0, 108.0, x1, 134.0));
    }
}

const ABOUT_SIDE: &str = "The faction, or one of its generals with units and prices of their own. Random is drawn when \
                          the match starts. The colour before it can be picked too: click it.";
const ABOUT_START: &str = "Where on the map they begin, by the numbers on its picture; you can also click one there. \
                           Random is drawn when the match starts, allies near each other.";
const ABOUT_TEAM: &str = "Players on one team see what the others see, can't hurt each other and win together.";

/// Where resting the cursor brings up an explanation, and the box it is in.
#[derive(Component)]
pub(super) struct TipZone(pub(super) Entity);

/// An explanation for what is at `(x0, y0, x1, y1)`. Fingers have no resting place, so none there.
fn tip(c: &mut ChildSpawnerCommands, kit: &Kit, text: &str, (x0, y0, x1, y1): (f32, f32, f32, f32)) {
    if kit.touch {
        return;
    }
    const WIDE: f32 = 340.0;
    let left = x0.min(1272.0 - WIDE);
    let below = y1 < 440.0;
    let (top, bottom) =
        if below { (percent((y1 + 6.0) / 7.2), Val::Auto) } else { (Val::Auto, percent((720.0 - y0 + 6.0) / 7.2)) };
    let node = Node { top, bottom, height: Val::Auto, ..rect(left, 0.0, left + WIDE, 0.0) };
    let frame = Node {
        border: UiRect::all(px(1)),
        border_radius: kit.round(ROUND_SMALL),
        padding: UiRect::axes(kit.u(14.0), kit.u(10.0)),
        ..node
    };
    let shown =
        c.spawn((frame, GlobalZIndex(30), BackgroundColor(RAISED), BorderColor::all(veil(0.3)), Visibility::Hidden));
    let shown = { shown }.with_child(kit.text(text, 14.0, TEXT, false)).id();
    c.spawn((TipZone(shown), RelativeCursorPosition::default(), rect(x0, y0, x1, y1)));
}

/// How long the cursor rests before an explanation shows.
const TIP_AFTER: f32 = 0.35;

/// Shows the explanation of what the cursor rests on, unless a list is open there.
pub(super) fn tips(
    ui: Res<Ui>,
    time: Res<Time<Real>>,
    zones: Query<(Entity, &TipZone, &RelativeCursorPosition)>,
    mut boxes: Query<&mut Visibility>,
    mut rested: Local<(Option<Entity>, f32)>,
) {
    let over = zones.iter().find(|(.., cur)| cur.cursor_over() && ui.combo.is_none()).map(|(e, ..)| e);
    *rested = if rested.0 == over { (over, rested.1 + time.delta_secs()) } else { (over, 0.0) };
    for (e, zone, _) in &zones {
        let on = Some(e) == over && rested.1 >= TIP_AFTER;
        if let Ok(mut v) = boxes.get_mut(zone.0) {
            v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
}

/// A value that can't change here: the human's own row, a free seat.
fn fixed(c: &mut ChildSpawnerCommands, kit: &Kit, s: &str, r: Node, color: Color) {
    let node = Node {
        border: UiRect::all(px(1)),
        border_radius: kit.round(ROUND_SMALL),
        padding: UiRect::horizontal(kit.u(12.0)),
        align_items: AlignItems::Center,
        ..r
    };
    c.spawn((node, BorderColor::all(veil(0.16)))).with_child(kit.text(s, 15.0, color, false));
}

/// Lines of a name and a value.
fn stats(c: &mut ChildSpawnerCommands, kit: &Kit, x: (f32, f32, f32), y0: f32, lines: &[(&str, String)]) {
    for (k, (name, value)) in lines.iter().enumerate() {
        let y = y0 + 27.0 * k as f32;
        label(c, kit, name, rect(x.0, y, x.1, y + 27.0), 15.0, MUTED, false);
        strong(c, kit, value, rect(x.1, y, x.2, y + 27.0), 15.0, TEXT);
    }
}

/// A side's colour in the match, as a swatch in a row.
fn swatch(c: &mut ChildSpawnerCommands, kit: &Kit, color: Color, r: Node) {
    c.spawn((Node { border_radius: kit.round(6.0), ..r }, BackgroundColor(color)));
}

/// A picture in a rounded frame.
fn picture(c: &mut ChildSpawnerCommands, kit: &Kit, image: Option<Handle<Image>>, r: Node) {
    let node = Node { border_radius: kit.round(ROUND_SMALL), ..r };
    match image {
        Some(img) => c.spawn((node, ImageNode::new(img))),
        None => c.spawn((node, BackgroundColor(veil(0.09)))),
    };
}

/// A text field: its text, and while typing a caret; a click starts typing into it.
fn entry(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, e: crate::lobby::Entry, r: Node) {
    field(c, kit, ui, e, ui.lobby.text(e), r);
}

/// An `entry` that shows `text`. What the next key replaces is marked.
fn field(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, e: crate::lobby::Entry, text: &str, r: Node) {
    let typing = ui.lobby.typing == Some(e);
    let node =
        Node { padding: UiRect::horizontal(kit.u(12.0)), column_gap: kit.u(1.0), overflow: Overflow::clip(), ..r };
    let mut cell = c.spawn(clickable(kit, Act::Type(Some(e)), Look::Cell, node));
    if typing {
        cell.insert(Focused);
    }
    cell.with_children(|t| {
        let mut shown = t.spawn((kit.text(text, 15.0, TEXT, false), TextLayout::default().with_no_wrap()));
        if typing && ui.lobby.fresh {
            shown.insert(BackgroundColor(ACCENT.with_alpha(0.35)));
        }
        if typing {
            t.spawn((Node { width: kit.u(2.0), height: kit.u(18.0), ..default() }, BackgroundColor(ACCENT)));
        }
    });
}

/// A general's picture: the alpha portrait when imported, else a tile in the faction's colour
/// with its tag.
fn portrait(c: &mut ChildSpawnerCommands, kit: &Kit, faction: Faction, general: Option<GeneralId>, r: Node) {
    if let Some(img) = kit.art(&crate::front::portrait(faction, general)) {
        picture(c, kit, Some(img), r);
        return;
    }
    let colour = crate::models::TEAM_PALETTE[faction as usize];
    c.spawn((
        Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: kit.round(ROUND_SMALL),
            ..r
        },
        BackgroundGradient::from(LinearGradient::to_bottom(vec![
            ColorStop::auto(colour.with_alpha(0.55)),
            ColorStop::auto(colour.with_alpha(0.12)),
        ])),
    ))
    .with_children(|t| match general {
        Some(g) => kit.sign(t, Icon::of_general(g), 96.0, TEXT),
        None => {
            t.spawn(kit.text(faction_tag(faction), 34.0, TEXT, true));
        }
    });
}

// ---- pages --------------------------------------------------------------------------------------

/// The main menu: the name, the ways to play as big rows with a word on each, and the rest small
/// under them, all at the left of the battlefield.
fn main_menu(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui) {
    c.spawn((Node { border_radius: kit.round(3.0), ..rect(64.0, 60.0, 70.0, 104.0) }, BackgroundColor(ACCENT)));
    strong(c, kit, "Half Past Zero", rect(84.0, 54.0, 560.0, 110.0), 54.0, TEXT);
    let play = [
        ("Training", "Learn the game in a first match, step by step", Act::StartTraining),
        ("Missions", "A campaign, each mission opening the next", Act::OpenMissions),
        ("Challenge", "One general against the eleven others in turn", Act::OpenChallenge),
        ("Skirmish", "Any map, up to eight sides, your rules", Act::OpenSetup),
        ("Onslaught", "Hold your base against ten waves", Act::OpenOnslaught),
        ("Online", "Up to eight, against each other or together", Act::OpenLobby),
    ];
    for (k, (name, what, act)) in play.into_iter().enumerate() {
        let y = 126.0 + 65.0 * k as f32;
        let node = Node {
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(kit.u(18.0)),
            ..rect(64.0, y, 504.0, y + 60.0)
        };
        c.spawn(clickable(kit, act, Look::Tile, node)).with_children(|b| {
            b.spawn((kit.text(name, 24.0, TEXT, true), LineHeight::RelativeToFont(1.1)));
            b.spawn((kit.text(what, 15.0, MUTED, false), LineHeight::RelativeToFont(1.2)));
        });
    }
    let rest = [
        ("Load game", Act::OpenFiles(saves::Kind::Save)),
        ("Replays", Act::OpenFiles(saves::Kind::Replay)),
        ("Generals", Act::OpenGenerals),
        ("Options", Act::OpenOptions),
        ("Controls", Act::ShowControls),
        // A page is left by closing it.
        ("Exit", Act::QuitGame),
    ];
    let here = |a: &Act| match a {
        Act::QuitGame => !crate::platform::WEB,
        Act::OpenGenerals => !g2_rules::rules().generals.is_empty(),
        _ => true,
    };
    for (k, (name, act)) in rest.into_iter().filter(|(_, a)| here(a)).enumerate() {
        let (x, y) = (64.0 + 148.0 * (k % 3) as f32, 522.0 + 50.0 * (k / 3) as f32);
        button(c, kit, name, act, Look::Quiet, rect(x, y, x + 144.0, y + 44.0), 18.0);
    }
    if ui.lobby.kept.is_some() {
        // Beside the menu at the bottom: the page's soundtrack player opens at the top right.
        card(c, kit, rect(528.0, 516.0, 948.0, 692.0));
        strong(c, kit, "Your match is still on", rect(556.0, 532.0, 920.0, 568.0), 22.0, TEXT);
        let what = "The page closed in the middle of an online match. Its seat is kept for five minutes.";
        label(c, kit, what, rect(556.0, 570.0, 920.0, 620.0), 15.0, MUTED, false);
        button(c, kit, "Rejoin", Act::Rejoin, Look::Primary, rect(556.0, 628.0, 920.0, 676.0), 18.0);
    }
    label(c, kit, "Free and open source", rect(82.0, 650.0, 504.0, 676.0), 14.0, FAINT, false);
}

fn controls(c: &mut ChildSpawnerCommands, kit: &Kit, mine: &Keys) {
    header(c, kit, "Controls", Act::BackToMain);
    let powers = ("F1–F9, {points}", "Powers and superweapons; spend general's points");
    let touch = [
        ("Tap", "Select one of yours; with units selected, order them: move, attack, gather, build, repair"),
        ("Double tap", "Select every one of its kind on screen"),
        ("Drag", "Look around"),
        ("Hold still, then drag", "Draw a box: selects the units in it that fight, or all if none do"),
        ("Pinch", "Zoom; two fingers also look around"),
        ("Tap the grid", "Build, train, research; holding a cell cancels one (full refund)"),
        (
            "Drag a building or a power",
            "Lifting the finger sets it down; a second finger beside it, or Turn, turns the building",
        ),
        ("Tap the minimap", "Go there"),
        ("Army, Builder", "Select every unit that fights; the next idle constructor"),
        ("Attack, then tap", "Attack-move: fight whatever is on the way"),
        ("Guard, then tap; Hold", "Keep to a spot or a unit and fight who comes near; stand and shoot"),
        ("Queue", "While it is lit, orders wait for the ones before them, and buildings follow each other"),
        ("Formation", "The selected keep their places and the slowest one's pace; again to end it"),
        ("Stop, Deploy, Unload", "Shown when the selection has them; abilities are in the build grid"),
        ("Deselect", "Select nothing, so the next tap selects instead of ordering"),
    ];
    let keyboard = [
        (
            "Left click, drag; double click",
            "Select (a box: fighting units first, Ctrl takes all); add every one of its kind on screen",
        ),
        (
            "Right click",
            "Context order: attack, gather, build, repair, move; with a factory on the ground: rally point",
        ),
        ("{attack-move}, then click", "Attack-move: fight whatever is on the way"),
        ("Ctrl + right click", "Fire at it, whatever it is: the ground, a house, a bridge, one of your own"),
        ("Shift (or {queue}) + an order", "Do it after the orders before it; with a building in hand, place several"),
        (
            "{stop}, {hold}, {guard}, {guard-air}",
            "Stop; hold the position; guard the spot or the unit clicked next, or only from aircraft",
        ),
        ("{scatter}", "Scatter: the selected get away from each other"),
        ("Minimap", "Left click: look there; right click: go there"),
        ("{formation}", "Formation: the selected keep their places and the slowest one's pace; again to end it"),
        (
            "Click / right-click the grid",
            "Build (drag as you place it to turn it), train, research, abilities; right-click cancels one",
        ),
        ("Ctrl + 0–9, 0–9", "Make a control group, select it (twice: go there)"),
        ("Shift / Alt + 0–9", "Add the group to the selection / go to it; Ctrl + Shift adds to it"),
        ("{select-all}, {select-kind}", "Select all fighting units on screen, select more of the selected kinds"),
        (
            "Wheel; edge, middle drag",
            "Zoom, look around; {up}, {left}, {down}, {right} and the arrows too, {turn-left} / {turn-right} turn",
        ),
        (
            "{deploy}, {unload}",
            "Deploy or transform; everyone out; abilities: {ability-1}, {ability-2}, {ability-3}, {ability-4}, {ability-5}",
        ),
        powers,
        ("{collector}, {builder}, {last-alert}", "Next collector; next idle constructor; go to the last attack"),
        (
            "{pause}, + / -, Esc, {mute}",
            "Pause, speed (or the buttons top left), menu, mute; {cancel-last} cancels the last",
        ),
    ];
    card(c, kit, rect(64.0, 100.0, 1216.0, 660.0));
    if !kit.touch {
        let r = rect(1022.0, 44.0, 1216.0, 88.0);
        button(c, kit, "Change the keys", Act::OpenKeys, Look::Button, r, 16.0);
    }
    let rows: &[(&str, &str)] = if kit.touch { &touch } else { &keyboard };
    let step = (552.0 / rows.len() as f32).min(36.8);
    for (k, &(keys, what)) in rows.iter().enumerate() {
        let y = 106.0 + step * k as f32;
        if k > 0 {
            c.spawn((Node { height: px(1), ..rect(88.0, y, 1192.0, y) }, BackgroundColor(HAIRLINE)));
        }
        strong(c, kit, &mine.fill(keys), rect(88.0, y, 390.0, y + step), 16.0, TEXT);
        label(c, kit, &mine.fill(what), rect(400.0, y, 1192.0, y + step), 16.0, MUTED, false);
    }
}

/// Every action and its key, a click on it asks for another.
fn keys(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, mine: &Keys) {
    use crate::keys::{Action, GROUPS};
    header(c, kit, "Keys", Act::OpenOptions);
    let actions: Vec<Action> = Action::all().collect();
    for (k, (name, range)) in GROUPS.into_iter().enumerate() {
        let x = 64.0 + 389.0 * k as f32;
        card(c, kit, rect(x, 100.0, x + 374.0, 628.0));
        strong(c, kit, name, rect(x + 20.0, 112.0, x + 354.0, 146.0), 20.0, TEXT);
        // As far apart as all of them fit on the card.
        let step = (470.0 / range.len() as f32).min(43.0);
        for (i, &a) in actions[range].iter().enumerate() {
            let y = 152.0 + step * i as f32;
            let foot = y + step - 7.0;
            label(c, kit, a.label(), rect(x + 20.0, y, x + 240.0, foot), 16.0, MUTED, false);
            let waits = ui.listening == Some(a);
            let (said, look) =
                if waits { ("Press a key".to_owned(), Look::Primary) } else { (mine.shown(a), Look::Cell) };
            let act = Act::Listen((!waits).then_some(a));
            button(c, kit, &said, act, look, rect(x + 244.0, y, x + 354.0, foot), 15.0);
        }
    }
    let said = match ui.listening {
        _ if !ui.key_note.is_empty() => ui.key_note.clone(),
        Some(a) => format!("Press the key for: {}. Esc leaves it as it is.", a.label()),
        None => "Click a key to change it. Numbers, F keys, arrows, + and - stay as they are.".to_owned(),
    };
    footnote(c, kit, &said, if ui.key_note.is_empty() { MUTED } else { ACCENT });
    button(c, kit, "Usual keys", Act::DefaultKeys, Look::Button, action(1), 18.0);
    button(c, kit, "Done", Act::OpenOptions, Look::Primary, action(0), 18.0);
}

/// The in-game menu: going on first, leaving last.
fn pause(c: &mut ChildSpawnerCommands, kit: &Kit, sim: &Sim, ui: &Ui) {
    // A match shared with another machine can't be saved, and one only watched not lost.
    let saving = saves::savable(sim).then_some(("Save game", Act::SaveGame));
    let losing = sim.playback.is_none().then_some(("Surrender", Act::Surrender));
    let items: Vec<(&str, Act)> = [
        Some(("Resume", Act::Resume)),
        saving,
        Some(("Options", Act::OpenOptions)),
        losing,
        Some(("Leave the match", Act::QuitToMenu)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let tall = 104.0 + 56.0 * items.len() as f32 + if ui.notice.is_some() { 34.0 } else { 0.0 };
    let top = (720.0 - tall) / 2.0;
    card(c, kit, rect(460.0, top, 820.0, top + tall));
    strong(c, kit, "Menu", rect(492.0, top + 22.0, 788.0, top + 66.0), 30.0, TEXT);
    let first = top + 84.0;
    for (k, &(s, act)) in items.iter().enumerate() {
        let y = first + 56.0 * k as f32;
        let look = if k == 0 { Look::Primary } else { Look::Button };
        button(c, kit, s, act, look, rect(492.0, y, 788.0, y + 48.0), 18.0);
    }
    if let Some(said) = &ui.notice {
        let y = first + 56.0 * items.len() as f32;
        label(c, kit, said, rect(480.0, y, 800.0, y + 28.0), 15.0, ACCENT, true);
    }
}

/// Saved games or replays, the newest first, and what can be done with the picked one.
fn files(c: &mut ChildSpawnerCommands, kit: &Kit, f: &Files) {
    let (name, open, none) = match f.kind {
        saves::Kind::Save => ("Load game", "Load", "No saved games yet. Save game is in the in-game menu."),
        saves::Kind::Replay => ("Replays", "Watch", "No replays yet. Every finished match is kept here."),
    };
    header(c, kit, name, Act::BackToMain);
    let columns = [(88.0, 520.0), (540.0, 860.0), (880.0, 990.0), (1010.0, 1192.0)];
    card(c, kit, rect(64.0, 100.0, 1216.0, 628.0));
    if f.list.is_empty() {
        label(c, kit, none, rect(88.0, 330.0, 1192.0, 390.0), 18.0, MUTED, true);
    } else {
        for (s, (x0, x1)) in ["Match", "Sides", "Length", "Saved"].into_iter().zip(columns) {
            heading(c, kit, s, rect(x0, 110.0, x1, 136.0));
        }
    }
    for (row, (i, e)) in f.list.iter().enumerate().skip(f.page * FILES_PER_PAGE).take(FILES_PER_PAGE).enumerate() {
        let y = 138.0 + 44.0 * row as f32;
        let on = f.picked == Some(i);
        button(c, kit, "", Act::PickFile(i), Look::Row { on }, rect(74.0, y, 1206.0, y + 41.0), 12.0);
        let r = &e.replay_of;
        let what = match r.mission.and_then(|(id, d)| Some((g2_rules::rules().missions.get(id.0 as usize)?, d))) {
            Some((m, d)) => format!("{} ({})", m.name, d.name()),
            None => map_title(&r.map),
        };
        let what = if e.auto { format!("Autosave: {what}") } else { what };
        let sides: Vec<&str> = r.sides.iter().map(|&s| faction_tag(s)).collect();
        let cells = [what, sides.join(", "), clock(r.ticks), saves::ago(e.modified)];
        for (k, (s, (x0, x1))) in cells.iter().zip(columns).enumerate() {
            c.spawn(Node { align_items: AlignItems::Center, overflow: Overflow::clip(), ..rect(x0, y, x1, y + 41.0) })
                .with_child((
                    kit.text(s, 16.0, if k == 0 { TEXT } else { MUTED }, k == 0),
                    TextLayout::default().with_no_wrap(),
                ));
        }
    }
    if let Some(why) = &f.refused {
        label(c, kit, why, rect(180.0, 648.0, 800.0, 694.0), 15.0, BAD, false);
    }
    if f.list.len() > FILES_PER_PAGE {
        icon_button(c, kit, Icon::Left, Act::FilePage(-1), rect(64.0, 648.0, 110.0, 694.0));
        icon_button(c, kit, Icon::Right, Act::FilePage(1), rect(118.0, 648.0, 164.0, 694.0));
    }
    if f.picked.is_some() {
        let ask = if f.deleting { "Really delete?" } else { "Delete" };
        button(c, kit, ask, Act::DeletePicked, Look::Button, action(1), 18.0);
        button(c, kit, open, Act::OpenPicked, Look::Primary, action(0), 18.0);
    }
}

/// A saved game being played through to where it was left.
fn loading(c: &mut ChildSpawnerCommands, kit: &Kit, what: &str, percent: u32) {
    card(c, kit, rect(440.0, 268.0, 840.0, 452.0));
    strong(c, kit, what, rect(472.0, 286.0, 740.0, 322.0), 18.0, TEXT);
    label(c, kit, &format!("{percent}%"), rect(760.0, 286.0, 808.0, 322.0), 18.0, MUTED, false);
    let track = Node { border_radius: kit.round(4.0), ..rect(472.0, 336.0, 808.0, 344.0) };
    c.spawn((track, BackgroundColor(TRACK))).with_child((
        Node {
            width: Val::Percent(percent.min(100) as f32),
            height: Val::Percent(100.0),
            border_radius: kit.round(4.0),
            ..default()
        },
        BackgroundColor(ACCENT),
    ));
    button(c, kit, "Cancel", Act::BackToMain, Look::Button, rect(560.0, 372.0, 720.0, 420.0), 18.0);
}

/// A match being set up: what it is, over a bar that has something running along it, since nobody
/// can say how far along it is. The web page's own (`#wait`) looks the same.
fn starting(c: &mut ChildSpawnerCommands, kit: &Kit, what: &str) {
    label(c, kit, what, rect(140.0, 288.0, 1140.0, 344.0), 36.0, TEXT, true);
    label(c, kit, "Preparing the battlefield", rect(340.0, 346.0, 940.0, 376.0), 16.0, MUTED, true);
    let track = Node { border_radius: kit.round(3.0), overflow: Overflow::clip(), ..rect(480.0, 398.0, 800.0, 404.0) };
    c.spawn((track, BackgroundColor(TRACK))).with_child(runner(kit));
}

/// What runs along a bar when nobody can say how far along it is.
fn runner(kit: &Kit) -> impl Bundle {
    let node = Node {
        position_type: PositionType::Absolute,
        left: percent(-crate::curtain::RUNNER),
        width: percent(crate::curtain::RUNNER),
        height: percent(100),
        border_radius: kit.round(3.0),
        ..default()
    };
    (node, BackgroundColor(ACCENT), crate::curtain::Runner)
}

/// The settings, each a field with its choices, and beside them what the mouse (or a finger) does
/// under the scheme chosen.
fn options(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, s: &Settings) {
    use crate::settings::{Modifier, Pan, Scheme};
    header(c, kit, "Options", Act::CancelOptions);
    let screen = [
        ("Fullscreen", Opt::Fullscreen),
        ("Picture quality", Opt::Quality),
        ("Interface size", Opt::HudSize),
        ("Sound volume", Opt::Sound),
        ("Music volume", Opt::Music),
        ("Battlefield camera", Opt::Camera),
        ("Shake the view at blasts", Opt::Shake),
    ];
    let mouse = [
        ("Control scheme", Opt::Scheme),
        ("Panning", Opt::Pan),
        ("Alternate mouse panning", Opt::AlternatePan),
        ("Pan at the screen's edge", Opt::EdgePan),
        ("Keep the mouse in the window", Opt::LockMouse),
        ("Pan speed", Opt::PanSpeed),
        ("Zoom speed", Opt::ZoomSpeed),
        ("Zoom key", Opt::ZoomModifier),
        ("Glide when zooming and jumping", Opt::Glide),
        ("Idle units strike back together", Opt::Retaliate),
    ];
    let rows = |c: &mut ChildSpawnerCommands, name: &str, rows: &[(&str, Opt)], x: f32| {
        strong(c, kit, name, rect(x, 112.0, x + 460.0, 146.0), 20.0, TEXT);
        for (k, &(name, opt)) in rows.iter().enumerate() {
            let y = 154.0 + 47.0 * k as f32;
            label(c, kit, name, rect(x, y, x + 270.0, y + 38.0), 16.0, MUTED, false);
            let (names, at) = option_choices(s, opt);
            let value = names[at].clone();
            let choices =
                names.into_iter().enumerate().map(|(i, n)| (n, Act::SetOption(opt, i as u8), i == at)).collect();
            combo(c, kit, ui, &value, Combo::Option(opt), choices, (x + 280.0, y, x + 512.0, y + 38.0));
        }
    };
    card(c, kit, rect(64.0, 100.0, 632.0, 628.0));
    card(c, kit, rect(648.0, 100.0, 1216.0, 628.0));
    let (select, order) = match s.scheme {
        Scheme::Classic => ("left", "left"),
        Scheme::Modern => ("left", "right"),
    };
    let pan_button = if s.pan_button() == MouseButton::Right { "right" } else { "middle" };
    let zoom = match s.zoom_modifier {
        Modifier::None => "the wheel".to_owned(),
        m => format!("{m:?} and the wheel"),
    };
    let mut lines = vec![
        format!("Select with the {select} mouse button, order with the {order} one."),
        "Place buildings and aim powers with the left one.".to_owned(),
        format!("Zoom with {zoom}."),
    ];
    if s.pan != Pan::Disabled {
        let edge = if s.edge_pan { " or at the screen's edge" } else { "" };
        lines.push(format!("Pan with the {pan_button} mouse button{edge}."));
    } else if s.edge_pan {
        lines.push("Pan at the screen's edge.".to_owned());
    }
    if kit.touch {
        lines = [
            "Tap to select, and again to order the selected units.",
            "Drag to look around, pinch to zoom.",
            "Hold a finger still, then drag, to select many.",
            "The settings at the right are a mouse's.",
        ]
        .map(str::to_owned)
        .to_vec();
    }
    strong(c, kit, "With these settings", rect(88.0, 484.0, 608.0, 512.0), 16.0, TEXT);
    let lines: Vec<_> = lines.iter().map(|l| (l.as_str(), 15.0, MUTED, false)).collect();
    prose(c, kit, rect(88.0, 516.0, 608.0, 626.0), &lines);
    rows(c, "Display and sound", &screen, 88.0);
    rows(c, "Mouse", &mouse, 672.0);
    button(c, kit, "Keys", Act::OpenKeys, Look::Button, action(2), 18.0);
    button(c, kit, "Reset all", Act::DefaultOptions, Look::Button, action(1), 18.0);
    button(c, kit, "Save", Act::AcceptOptions, Look::Primary, action(0), 18.0);
}

/// The skirmish page: a row a side (who plays it, colour, faction or general, start, team), the map
/// beside them, the match's rules under them, and what kind of match it is. With the map list open,
/// that replaces it.
fn setup(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    ui: &Ui,
    maps: Option<&[g2_maps::SkirmishMap]>,
    (preview, making): (Option<Handle<Image>>, &Making),
    spots: &[Vec2],
) {
    if ui.map_select.is_some() {
        map_select(c, kit, ui, maps, (preview, making), &ui.config.map, Act::MapPick);
        return;
    }
    let slots = &ui.config.slots;
    let onslaught = ui.config.onslaught();
    let starts = starts_on(maps.unwrap_or_default(), &ui.config.map).unwrap_or(2);
    let seats = MAX_PLAYERS.min(starts.max(slots.len()));
    header(c, kit, if onslaught { "Onslaught" } else { "Skirmish" }, Act::BackToMain);
    quick_setup(c, kit, ui, slots.len() < seats, slots.len(), false, Act::Quick, Act::ResetSetup);
    card(c, kit, rect(64.0, 100.0, 836.0, 458.0));
    card(c, kit, rect(852.0, 100.0, 1216.0, 458.0));
    card(c, kit, rect(852.0, 474.0, 1216.0, 628.0));
    let rules = Terms {
        credits: ui.config.credits,
        options: ui.config.options,
        seed: Some(ui.config.seed),
        coop: None,
        aoc: slots.iter().any(|s| s.side.random || s.side.faction == Faction::Aoc),
        edit: Some((Act::SetCredits, Act::SetOptions)),
    };
    terms(c, kit, ui, &rules);
    columns(
        c,
        kit,
        &[
            (
                "Player",
                88.0,
                264.0,
                "Who plays: you, or a computer at one of its levels. Let one play for you, and you watch the match \
                 with nothing hidden.",
            ),
            ("Side", 320.0, 570.0, ABOUT_SIDE),
            ("Start", 580.0, 686.0, ABOUT_START),
            ("Team", 696.0, 812.0, ABOUT_TEAM),
        ],
    );
    let picks: Vec<_> = slots.iter().map(|s| s.start).collect();
    let picked: Vec<_> = slots.iter().map(|s| s.colour).collect();
    let colours = crate::lots::colours(&slots.iter().map(|s| (s.side, s.colour)).collect::<Vec<_>>());
    let n = slots.len();
    for (i, y) in (0..seats).map(|i| (i, 136.0 + 39.5 * i as f32)) {
        let at = |x0: f32, x1: f32| rect(x0, y, x1, y + 35.0);
        let span = |x0: f32, x1: f32| (x0, y, x1, y + 35.0);
        // An AI seat's levels; the last seat beyond two may also be closed.
        let levels = |now: Option<AiLevel>, closable: bool| {
            let mut v: Vec<Choice> = [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard, AiLevel::Onslaught]
                .into_iter()
                .map(|l| (ai_name(l).to_owned(), Act::SetPlayer(i, Some(l)), now == Some(l)))
                .collect();
            if closable {
                v.push(("Closed".to_owned(), Act::SetPlayer(i, None), false));
            }
            v
        };
        let Some(slot) = slots.get(i) else {
            if i == n {
                combo(c, kit, ui, "Add a player", Combo::Player(i), levels(None, false), span(88.0, 264.0));
            } else {
                fixed(c, kit, "Open", at(88.0, 264.0), FAINT);
            }
            continue;
        };
        if i == 0 {
            let watch = |l: AiLevel| format!("Watch: {}", ai_name(l));
            let levels = [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard];
            let mut who = vec![("You".to_owned(), Act::SetPlayer(0, None), slot.ai.is_none())];
            who.extend(levels.map(|l| (watch(l), Act::SetPlayer(0, Some(l)), slot.ai == Some(l))));
            combo(c, kit, ui, &slot.ai.map_or("You".to_owned(), watch), Combo::Player(0), who, span(88.0, 264.0));
        } else {
            let level = slot.ai.unwrap_or_default();
            let choices = levels(Some(level), i > 1 && i == n - 1);
            combo(c, kit, ui, ai_name(level), Combo::Player(i), choices, span(88.0, 264.0));
        }
        colour_cell(c, kit, ui, i, colours[i], &picked, Some(Act::SetColour), span(274.0, 310.0));
        let sides = side_choices(slot.side, |side| Act::SetSide(i, side));
        combo(c, kit, ui, &side_name(slot.side), Combo::Side(i), sides, span(320.0, 570.0));
        let places = start_choices(i, &picks, starts, Act::SetStart);
        combo(c, kit, ui, &start_name(slot.start), Combo::Start(i), places, span(580.0, 686.0));
        let teams = (0..=MAX_TEAMS).map(|t| (team_name(t), Act::SetTeam(i, t), t == slot.team)).collect();
        combo(c, kit, ui, &team_name(slot.team), Combo::Team(i), teams, span(696.0, 812.0));
    }
    // The map: preview with its starts, name, and the button to the map selection.
    start_map(c, kit, preview, spots, &picks, &colours, 0, Act::SetStart);
    progress(c, kit, making, rect(924.0, 116.0, 1144.0, 336.0));
    let random = g2_maps::random::Recipe::named(&ui.config.map).ok();
    let (title, aside) = match random {
        Some(r) => (r.scene().title().to_owned(), r.code()),
        None => (map_title(&ui.config.map), format!("{starts} starts")),
    };
    strong(c, kit, &title, rect(876.0, 344.0, 1090.0, 392.0), 18.0, TEXT);
    label(c, kit, &aside, rect(1100.0, 344.0, 1192.0, 392.0), 15.0, MUTED, false);
    let mut left = 876.0;
    if random.is_some() {
        button(c, kit, "New map", Act::NewMap, Look::Button, rect(left, 398.0, 1029.0, 442.0), 16.0);
        left = 1039.0;
    }
    button(c, kit, "Change map", Act::ToggleMapList, Look::Button, rect(left, 398.0, 1192.0, 442.0), 16.0);
    // What this match is.
    let mode = if onslaught {
        "The enemy has no base. Ten waves of its army come at you, the first at 2:30, then one every 75 seconds. \
         Outlast the last one."
    } else {
        "Destroy every enemy base building; defences don't count. Players on one team win together."
    };
    let mut lines = vec![("How to win", 16.0, TEXT, true), (mode, 15.0, MUTED, false)];
    if slots[0].ai.is_some() {
        lines.push(("You only watch: a computer plays the first side.", 15.0, ACCENT, false));
    }
    prose(c, kit, rect(876.0, 490.0, 1192.0, 620.0), &lines);
    if let Some(why) = &ui.start_refused {
        footnote(c, kit, why, WARN);
    }
    button(c, kit, "Start match", Act::Start, Look::Primary, action(0), 18.0);
}

/// The map list with the picked map's preview beside it. `current` is lit; a row does `pick` (the
/// skirmish page keeps the list open on a pick, the network host's closes it). Random
/// maps have a row before all others.
fn map_select(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    ui: &Ui,
    maps: Option<&[g2_maps::SkirmishMap]>,
    (preview, making): (Option<Handle<Image>>, &Making),
    current: &str,
    pick: fn(usize) -> Act,
) {
    header(c, kit, "Choose a map", Act::CancelMapList);
    card(c, kit, rect(64.0, 100.0, 836.0, 628.0));
    card(c, kit, rect(852.0, 100.0, 1216.0, 628.0));
    let Some(maps) = maps else {
        label(c, kit, "Loading the maps…", rect(88.0, 330.0, 812.0, 390.0), 18.0, MUTED, true);
        return;
    };
    let random = g2_maps::random::Recipe::named(current).ok();
    let first = ("Random map".to_owned(), 2, Act::RandomMap, random.is_some());
    let rows = maps.iter().enumerate().map(|(i, m)| (map_title(&m.name), m.starts, pick(i), m.name == current));
    let pages = (maps.len() + 1).div_ceil(MAPS_PER_PAGE);
    let page = ui.map_page.min(pages - 1);
    let shown = std::iter::once(first).chain(rows).skip(page * MAPS_PER_PAGE).take(MAPS_PER_PAGE);
    for (line, (title, starts, act, on)) in shown.enumerate() {
        let (column, row) = (line / (MAPS_PER_PAGE / 2), line % (MAPS_PER_PAGE / 2));
        let (x, y) = (76.0 + 376.0 * column as f32, 112.0 + 42.0 * row as f32);
        let node = Node {
            padding: UiRect::horizontal(kit.u(12.0)),
            justify_content: JustifyContent::SpaceBetween,
            overflow: Overflow::clip(),
            ..rect(x, y, x + 372.0, y + 39.0)
        };
        c.spawn(clickable(kit, act, Look::Row { on }, node)).with_children(|r| {
            r.spawn((kit.text(&title, 16.0, TEXT, false), TextLayout::default().with_no_wrap()));
            r.spawn((kit.text(&starts.to_string(), 15.0, MUTED, false), TextLayout::default().with_no_wrap()));
        });
    }
    picture(c, kit, preview, rect(876.0, 124.0, 1192.0, 440.0));
    progress(c, kit, making, rect(876.0, 124.0, 1192.0, 440.0));
    let starts = starts_on(maps, current).unwrap_or(2);
    match random {
        Some(recipe) => random_map(c, kit, ui, recipe),
        None => {
            strong(c, kit, &map_title(current), rect(876.0, 452.0, 1192.0, 500.0), 22.0, TEXT);
            let players = format!("For up to {starts} players");
            label(c, kit, &players, rect(876.0, 500.0, 1192.0, 526.0), 15.0, MUTED, false);
        }
    }
    icon_button(c, kit, Icon::Left, Act::MapPage(-1), rect(64.0, 648.0, 110.0, 694.0));
    icon_button(c, kit, Icon::Right, Act::MapPage(1), rect(118.0, 648.0, 164.0, 694.0));
    let count = format!("Page {} of {pages}, {} maps", page + 1, maps.len());
    label(c, kit, &count, rect(182.0, 648.0, 700.0, 694.0), 15.0, MUTED, false);
    // Here, as the card is full.
    if let Some(note) = &ui.map_note {
        let (text, colour) = match note {
            Ok(done) => (done, TEXT),
            Err(why) => (why, WARN),
        };
        label(c, kit, text, rect(400.0, 644.0, 1004.0, 698.0), 15.0, colour, false);
    }
    button(c, kit, "Use this map", Act::ToggleMapList, Look::Primary, action(0), 18.0);
}

/// Under the picture of a random map: its scene, the code that leads to it again, here or on a friend's
/// machine, and the button to another one.
fn random_map(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, recipe: g2_maps::random::Recipe) {
    use crate::lobby::Entry;
    strong(c, kit, recipe.scene().title(), rect(876.0, 446.0, 1192.0, 484.0), 22.0, TEXT);
    label(c, kit, "For 2 players", rect(1094.0, 446.0, 1192.0, 484.0), 15.0, MUTED, false);
    label(c, kit, "Map code", rect(876.0, 490.0, 964.0, 530.0), 15.0, MUTED, false);
    let code = if ui.lobby.typing == Some(Entry::Map) { ui.lobby.map_code.clone() } else { recipe.code() };
    field(c, kit, ui, Entry::Map, &code, rect(966.0, 490.0, 1106.0, 530.0));
    button(c, kit, "Copy", Act::CopyMapCode, Look::Button, rect(1114.0, 490.0, 1192.0, 530.0), 15.0);
    button(c, kit, "New map", Act::NewMap, Look::Button, rect(876.0, 538.0, 1192.0, 580.0), 16.0);
    let what = "The same code gives everyone the same map.";
    label(c, kit, what, rect(876.0, 586.0, 1192.0, 620.0), 13.5, MUTED, false);
}

/// Over the place of a random map's picture while there is none: that it is being made, or why it can't be.
fn progress(c: &mut ChildSpawnerCommands, kit: &Kit, making: &Making, r: Node) {
    let what = match making {
        Making::Busy => "Making the map…",
        Making::Failed(why) => why,
        Making::Done => return,
    };
    let node = Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: kit.u(12.0),
        padding: UiRect::all(kit.u(12.0)),
        ..r
    };
    c.spawn(node).with_children(|c| {
        c.spawn((kit.text(what, 15.0, MUTED, false), TextLayout::default().with_justify(Justify::Center)));
        if matches!(making, Making::Busy) {
            let track = Node {
                width: kit.u(150.0),
                height: kit.u(6.0),
                border_radius: kit.round(3.0),
                overflow: Overflow::clip(),
                ..default()
            };
            c.spawn((track, BackgroundColor(TRACK))).with_child(runner(kit));
        }
    });
}

/// The lobby: the open games, the picked one's details, who the player is, and a code to join by.
fn lobby(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, net: &crate::lobby::Net) {
    use crate::lobby::Entry;
    header(c, kit, "Online", Act::LeaveLobby);
    card(c, kit, rect(64.0, 100.0, 780.0, 628.0));
    card(c, kit, rect(796.0, 100.0, 1216.0, 262.0));
    card(c, kit, rect(796.0, 278.0, 1216.0, 498.0));
    card(c, kit, rect(796.0, 514.0, 1216.0, 628.0));
    let (games, state) = match net {
        crate::lobby::Net::Browsing(d) => {
            let state = match &d.trouble {
                Some(why) => why.as_str(),
                None if !d.answered => "Asking the server…",
                None => "No open games right now. Host one, and send others its link.",
            };
            (d.games.as_slice(), state)
        }
        _ => (&[][..], ""),
    };
    strong(c, kit, "Open games", rect(88.0, 112.0, 756.0, 146.0), 20.0, TEXT);
    for (i, g) in games.iter().take(10).enumerate() {
        let y = 154.0 + 46.0 * i as f32;
        let state = match (g.compatible, g.at.open()) {
            (false, _) => "Other version".to_owned(),
            (_, false) => "Full".to_owned(),
            _ => format!("{} of {}", g.at.taken, g.at.total),
        };
        let on = ui.lobby.picked.as_ref() == Some(&g.at.code);
        let node = Node {
            padding: UiRect::horizontal(kit.u(12.0)),
            column_gap: kit.u(12.0),
            overflow: Overflow::clip(),
            ..rect(76.0, y, 768.0, y + 43.0)
        };
        c.spawn(clickable(kit, Act::PickGame(i), Look::Row { on }, node)).with_children(|r| {
            r.spawn((kit.text(&g.at.name, 16.0, TEXT, true), TextLayout::default().with_no_wrap()));
            let map = Node { flex_grow: 1.0, ..default() };
            r.spawn(map).with_child((
                kit.text(&map_title(&g.at.map), 15.0, MUTED, false),
                TextLayout::default().with_no_wrap(),
            ));
            r.spawn((kit.text(&state, 15.0, MUTED, false), TextLayout::default().with_no_wrap()));
        });
    }
    if games.is_empty() {
        label(c, kit, state, rect(120.0, 330.0, 724.0, 400.0), 16.0, MUTED, true);
    }
    match games.iter().find(|g| Some(&g.at.code) == ui.lobby.picked.as_ref()) {
        Some(g) => {
            strong(c, kit, &g.at.name, rect(820.0, 290.0, 1192.0, 324.0), 20.0, TEXT);
            let info = [
                ("Map", map_title(&g.at.map)),
                ("Mode", (if g.at.waves { "Onslaught together" } else { "Versus" }).to_owned()),
                ("Players", format!("{} of {}", g.at.taken, g.at.total)),
                ("Code", g.at.code.clone()),
            ];
            stats(c, kit, (820.0, 920.0, 1192.0), 330.0, &info);
        }
        None => prose(
            c,
            kit,
            rect(820.0, 296.0, 1192.0, 490.0),
            &[
                ("Up to eight players", 20.0, TEXT, true),
                (
                    "Host opens a game with a seat for every start of the map. Others take one from the list, by its \
                     code or by the link you send, and the computer can play too. Join takes the game picked in the \
                     list.",
                    15.0,
                    MUTED,
                    false,
                ),
            ],
        ),
    }
    heading(c, kit, "Join by code", rect(820.0, 524.0, 1192.0, 552.0));
    entry(c, kit, ui, Entry::Code, rect(820.0, 556.0, 1040.0, 600.0));
    button(c, kit, "Join", Act::JoinByCode, Look::Button, rect(1052.0, 556.0, 1192.0, 600.0), 16.0);
    // Last: its list opens over the cards below.
    label(c, kit, "Name", rect(820.0, 124.0, 890.0, 166.0), 15.0, MUTED, false);
    entry(c, kit, ui, Entry::Name, rect(896.0, 124.0, 1192.0, 166.0));
    label(c, kit, "Side", rect(820.0, 186.0, 890.0, 228.0), 15.0, MUTED, false);
    let sides = side_choices(ui.lobby.side, Act::NetSide);
    let side = side_name(ui.lobby.side);
    combo(c, kit, ui, &side, Combo::NetSide, sides, (896.0, 186.0, 1192.0, 228.0));
    if let Some(note) = &ui.lobby.note {
        footnote(c, kit, note, WARN);
    }
    let (host, join) =
        if ui.lobby.picked.is_some() { (Look::Button, Look::Primary) } else { (Look::Primary, Look::Button) };
    button(c, kit, "Join game", Act::JoinGame, join, action(1), 18.0);
    button(c, kit, "Host game", Act::HostGame, host, action(0), 18.0);
}

/// A game before it starts: a row a seat with a check once its player is ready, the map and the
/// mode, the code it is joined by, and who came and went. The host sets all of it but the others'
/// sides.
#[allow(clippy::too_many_arguments)]
fn net_game(
    c: &mut ChildSpawnerCommands,
    kit: &Kit,
    ui: &Ui,
    net: &crate::lobby::Net,
    maps: Option<&[g2_maps::SkirmishMap]>,
    (preview, making): (Option<Handle<Image>>, &Making),
    spots: &[Vec2],
) {
    use crate::lobby::{Fill, Kind};
    let game = net.game();
    if ui.map_select.is_some()
        && let Some(g) = game.as_ref().filter(|g| g.host)
    {
        let map = ui.map_draft.as_deref().unwrap_or(&g.map);
        map_select(c, kit, ui, maps, (preview, making), map, Act::NetMap);
        return;
    }
    header(c, kit, "Game lobby", Act::LeaveGame);
    card(c, kit, rect(64.0, 100.0, 836.0, 458.0));
    card(c, kit, rect(852.0, 474.0, 1216.0, 628.0));
    let mut lines = net.log();
    let Some(game) = game else {
        label(c, kit, "Connecting…", rect(88.0, 230.0, 812.0, 290.0), 18.0, MUTED, true);
        lines.extend(ui.lobby.note.clone());
        let lines: Vec<_> = lines.iter().map(|l| (l.as_str(), 15.0, MUTED, false)).collect();
        prose(c, kit, rect(876.0, 486.0, 1192.0, 620.0), &lines);
        return;
    };
    let host = game.host;
    // The code it is joined by, for the host; who came and went: the newest, as far back as there is room.
    let mut top = 484.0;
    if let crate::lobby::Net::Hosting(h) = net {
        match h.code.as_deref() {
            Some(code) => {
                strong(c, kit, code, rect(876.0, 480.0, 1010.0, 522.0), 32.0, ACCENT);
                let how = "Others join with this code or the link Invite sends.";
                label(c, kit, how, rect(1018.0, 480.0, 1192.0, 522.0), 12.5, MUTED, false);
            }
            None => label(c, kit, "Opening the game…", rect(876.0, 482.0, 1192.0, 522.0), 16.0, MUTED, false),
        }
        top = 530.0;
    }
    lines.push(
        (if host {
            "You can start once everyone is ready. Any change asks them again."
        } else {
            "Press Ready when you are; the host starts the game. If the host changes something, you are asked again."
        })
        .to_owned(),
    );
    let shown = lines.len().saturating_sub(if host { 3 } else { 4 });
    let lines: Vec<_> = lines[shown..].iter().map(|l| (l.as_str(), 14.0, MUTED, false)).collect();
    prose(c, kit, rect(876.0, top, 1192.0, 624.0), &lines);

    let there = |r: &&crate::lobby::Row| r.kind != Kind::Open;
    let own = game.rows.iter().position(|r| r.own).unwrap_or(0);
    if host {
        let free = game.rows.iter().any(|r| r.kind == Kind::Open);
        let players = game.rows.iter().filter(there).count();
        quick_setup(c, kit, ui, free, players, game.coop, Act::NetQuick, Act::NetDefaults);
    }
    let rules = Terms {
        credits: game.credits,
        options: game.options,
        seed: None,
        coop: Some(game.coop),
        aoc: game.rows.iter().filter(there).any(|r| r.side.random || r.side.faction == Faction::Aoc),
        edit: host.then_some((Act::NetCredits, Act::NetOptions)),
    };
    terms(c, kit, ui, &rules);

    // Who takes a free seat brings their own colour, so it holds none until then.
    let rows: Vec<_> = game.rows.iter().filter(there).map(|r| (r.side, r.colour)).collect();
    let mut known = crate::lots::colours(&rows).into_iter();
    let colours: Vec<Option<usize>> =
        game.rows.iter().map(|r| if there(&r) { known.next().flatten() } else { None }).collect();
    let picks: Vec<_> = game.rows.iter().map(|r| r.start).collect();
    let picked: Vec<_> = game.rows.iter().map(|r| r.colour).collect();
    card(c, kit, rect(852.0, 100.0, 1216.0, 458.0));
    start_map(c, kit, preview, spots, &picks, &colours, own, Act::NetPlace);
    progress(c, kit, making, rect(924.0, 116.0, 1144.0, 336.0));
    let random = g2_maps::random::Recipe::named(&game.map).ok();
    match random {
        Some(r) => {
            strong(c, kit, r.scene().title(), rect(876.0, 344.0, 1090.0, 392.0), 18.0, TEXT);
            label(c, kit, &r.code(), rect(1100.0, 344.0, 1192.0, 392.0), 15.0, MUTED, false);
        }
        None => strong(c, kit, &map_title(&game.map), rect(876.0, 344.0, 1192.0, 392.0), 18.0, TEXT),
    }
    let mut left = 876.0;
    if random.is_some() {
        let (s, act) = if host { ("New map", Act::NewMap) } else { ("Copy map code", Act::CopyMapCode) };
        let right = if host { 1029.0 } else { 1192.0 };
        button(c, kit, s, act, Look::Button, rect(left, 398.0, right, 442.0), 16.0);
        left = 1039.0;
    }
    if host {
        button(c, kit, "Change map", Act::ToggleMapList, Look::Button, rect(left, 398.0, 1192.0, 442.0), 16.0);
    }

    heading(c, kit, "Ready", rect(82.0, 108.0, 132.0, 134.0));
    columns(
        c,
        kit,
        &[
            (
                "Player",
                136.0,
                300.0,
                "Who sits here: someone who joined, a computer at one of its levels, or nobody yet. Seats still open \
                 stay empty when the match starts.",
            ),
            ("Side", 348.0, 574.0, ABOUT_SIDE),
            ("Start", 582.0, 686.0, ABOUT_START),
            ("Team", 694.0, 812.0, ABOUT_TEAM),
        ],
    );
    let n = game.rows.len();
    let seat = |i: usize, now: Option<&Kind>| {
        let levels = [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard];
        let mut v: Vec<Choice> = vec![("Open".to_owned(), Act::NetSeat(i, Fill::Open), now == Some(&Kind::Open))];
        v.extend(
            levels
                .map(|l| (ai_name(l).to_owned(), Act::NetSeat(i, Fill::Computer(l)), now == Some(&Kind::Computer(l)))),
        );
        if now.is_some() {
            v.push(("Closed".to_owned(), Act::NetSeat(i, Fill::Closed), false));
        }
        v
    };
    let row_y = |i: usize| 136.0 + 39.5 * i as f32;
    for (i, row) in game.rows.iter().enumerate() {
        let y = row_y(i);
        let at = |x0: f32, x1: f32| rect(x0, y, x1, y + 35.0);
        let span = |x0: f32, x1: f32| (x0, y, x1, y + 35.0);
        let name = match &row.kind {
            Kind::Open => "Open",
            Kind::Computer(level) => ai_name(*level),
            Kind::Waves => "Onslaught",
            Kind::Player { name, .. } => name,
        };
        // The mark: filled once ready; the host always is.
        if let Kind::Player { ready, .. } = row.kind {
            let (fill, edge) = if ready { (GOOD, GOOD) } else { (Color::NONE, veil(0.4)) };
            c.spawn((
                Node {
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::MAX,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..rect(90.0, y + 4.5, 116.0, y + 30.5)
                },
                BackgroundColor(fill),
                BorderColor::all(edge),
            ))
            .with_children(|m| {
                if ready {
                    kit.sign(m, Icon::Check, 15.0, ON_ACCENT);
                }
            });
        }
        let waves = row.kind == Kind::Waves;
        if host && i > 0 && !waves {
            combo(c, kit, ui, name, Combo::NetSeat(i), seat(i, Some(&row.kind)), span(136.0, 300.0));
        } else {
            let ink = match row.kind {
                _ if row.own => ACCENT,
                Kind::Open => FAINT,
                _ => TEXT,
            };
            fixed(c, kit, name, at(136.0, 300.0), ink);
        }
        let (now, side) = (row.side, side_name(row.side));
        // Whoever takes a free seat brings their own side, start and colour.
        if row.kind != Kind::Open {
            let mine = row.own || host && matches!(row.kind, Kind::Computer(_));
            let act = mine.then_some(Act::NetColour as fn(usize, Option<u8>) -> Act);
            colour_cell(c, kit, ui, i, colours[i], &picked, act, span(308.0, 340.0));
            let start = start_name(row.start);
            if mine {
                let places = start_choices(i, &picks, spots.len(), Act::NetPlace);
                combo(c, kit, ui, &start, Combo::Start(i), places, span(582.0, 686.0));
            } else if !waves {
                fixed(c, kit, &start, at(582.0, 686.0), TEXT);
            }
        }
        match row.kind {
            Kind::Open => {}
            _ if row.own => {
                combo(c, kit, ui, &side, Combo::NetSide, side_choices(now, Act::NetSide), span(348.0, 574.0));
            }
            Kind::Computer(_) if host => {
                let sides = side_choices(now, |side| Act::NetRowSide(i, side));
                combo(c, kit, ui, &side, Combo::NetRowSide(i), sides, span(348.0, 574.0));
            }
            _ => fixed(c, kit, &side, at(348.0, 574.0), TEXT),
        }
        if host && !game.coop {
            let teams = (0..=MAX_TEAMS).map(|t| (team_name(t), Act::NetTeam(i, t), t == row.team)).collect();
            combo(c, kit, ui, &team_name(row.team), Combo::NetTeam(i), teams, span(694.0, 812.0));
        } else {
            fixed(c, kit, &team_name(row.team), at(694.0, 812.0), TEXT);
        }
    }
    if game.more {
        let y = row_y(n);
        // The waves' row is none of the host's.
        let i = n - usize::from(game.coop);
        combo(c, kit, ui, "Add a seat", Combo::NetSeat(i), seat(i, None), (136.0, y, 300.0, y + 35.0));
    }
    match (&ui.lobby.note, &ui.map_note, &game.hold) {
        (Some(why), ..) | (_, Some(Err(why)), _) | (.., Some((why, true))) => footnote(c, kit, why, WARN),
        (_, Some(Ok(done)), _) => footnote(c, kit, done, TEXT),
        (.., Some((what, _))) => footnote(c, kit, what, MUTED),
        _ => {}
    }
    if host {
        if matches!(net, crate::lobby::Net::Hosting(h) if h.code.is_some()) {
            button(c, kit, "Invite", Act::InviteFriend, Look::Button, action(1), 18.0);
        }
        let s = if game.ready { "Starting…" } else { "Start match" };
        button(c, kit, s, Act::NetStart, Look::Primary, action(0), 18.0);
    } else {
        let (s, look) = match game.ready {
            _ if game.making => ("Making the map…", Look::Button),
            _ if game.hold.is_some() => ("Can't play this", Look::Button),
            true => ("Not ready", Look::Button),
            false => ("Ready", Look::Primary),
        };
        button(c, kit, s, Act::NetAccept, look, action(0), 18.0);
    }
}

/// The score screen: the outcome, a row of totals a player, the match's details below.
fn end_screen(c: &mut ChildSpawnerCommands, kit: &Kit, sim: &Sim, ui: &Ui) {
    let world = &sim.world;
    let winner = world.winner();
    // Watching two AIs play (the local player is one of them) has no victory to claim.
    let watched = world.is_ai(sim.local) || sim.playback.is_some();
    // A side wins together: an ally who fell before the end won too, as in Generals.
    let (headline, ink) = match winner {
        // A mission's result is the mission's, whoever played the seat.
        _ if let Some(won) = world.mission().and_then(|r| r.result) => {
            if won {
                ("Mission accomplished", ACCENT)
            } else {
                ("Mission failed", BAD)
            }
        }
        _ if watched => ("Match over", TEXT),
        Some(_) if world.won(sim.local) => ("Victory", ACCENT),
        Some(_) => ("Defeat", BAD),
        None => ("Match over", TEXT),
    };
    strong(c, kit, headline, rect(64.0, 34.0, 900.0, 104.0), 60.0, ink);
    let map = &sim.setup.map.name;
    let about = format!("{}  ·  {}  ·  seed {}", map_title(map), clock(world.tick()), sim.setup.seed);
    label(c, kit, &about, rect(66.0, 106.0, 900.0, 136.0), 17.0, MUTED, false);
    let columns = [
        ("Player", 116.0, 330.0),
        ("Units built", 330.0, 436.0),
        ("Units lost", 436.0, 542.0),
        ("Buildings built", 542.0, 658.0),
        ("Buildings lost", 658.0, 774.0),
        ("Kills", 774.0, 870.0),
        ("Money", 870.0, 1010.0),
        ("Result", 1010.0, 1196.0),
    ];
    let rows = world.players().len();
    let end = 192.0 + 38.0 * rows as f32;
    card(c, kit, rect(64.0, 150.0, 1216.0, end + 8.0));
    for (k, (s, x0, x1)) in columns.into_iter().enumerate() {
        label(c, kit, s, rect(x0, 158.0, x1, 188.0), 14.0, MUTED, k > 0);
    }
    for i in 0..rows {
        let id = PlayerId(i as u8);
        let s = world.stats(id);
        let y = 192.0 + 38.0 * i as f32;
        c.spawn((Node { height: px(1), ..rect(84.0, y, 1196.0, y) }, BackgroundColor(HAIRLINE)));
        swatch(c, kit, sim.team_color(id), rect(84.0, y + 11.0, 102.0, y + 27.0));
        let won = world.won(id);
        let result = match s.defeated_at {
            Some(t) => format!("Out at {}", clock(t)),
            None if won => "Winner".to_owned(),
            None => String::new(),
        };
        let values = [
            side_name(Pick { faction: world.player(id).faction, general: world.player(id).general, random: false }),
            s.units_built.to_string(),
            s.units_lost.to_string(),
            s.buildings_built.to_string(),
            s.buildings_lost.to_string(),
            s.kills.to_string(),
            format!("${}", thousands(s.earned)),
            result,
        ];
        for (k, (v, (_, x0, x1))) in values.iter().zip(columns).enumerate() {
            let color = if won && k == 7 { ACCENT } else { TEXT };
            label(c, kit, v, rect(x0, y, x1, y + 38.0), 16.0, color, k > 0);
        }
    }
    let mut lines: Vec<(String, Color, bool)> = Vec::new();
    if sim.playback.as_ref().is_some_and(|p| p.strayed) {
        let why = "The replay stops here: it was recorded by another version of the game, whose rules differ.";
        lines.push((why.to_owned(), WARN, false));
    }
    if let Some(run) = world.mission() {
        let outcome = match run.result {
            Some(true) => "accomplished",
            Some(false) => "failed",
            None => "abandoned",
        };
        lines.push((format!("{}: {outcome}", run.def.name), TEXT, true));
        for (o, s) in run.def.objectives.iter().zip(&run.objectives) {
            let (_, ink) = objective_mark(*s);
            lines.push((o.text.to_owned(), ink, false));
        }
    }
    if !lines.is_empty() && end < 560.0 {
        card(c, kit, rect(64.0, end + 24.0, 1216.0, 628.0));
        let lines: Vec<_> = lines.iter().map(|(s, ink, bold)| (s.as_str(), 16.0, *ink, *bold)).collect();
        prose(c, kit, rect(88.0, end + 38.0, 1192.0, 622.0), &lines);
    }
    let menu = |c: &mut ChildSpawnerCommands| {
        button(c, kit, "Main menu", Act::QuitToMenu, Look::Button, rect(64.0, 648.0, 258.0, 694.0), 18.0);
    };
    menu(c);
    if sim.playback.is_some() {
        button(c, kit, "Replays", Act::OpenFiles(saves::Kind::Replay), Look::Primary, action(0), 18.0);
        return;
    }
    if let Some(battle) = crate::challenge::Battle::of(sim) {
        // A win leads on to the next battle, the ladder's page opening there.
        let on = world.won(sim.local) && battle.rung + 1 < crate::challenge::RUNGS;
        let (next, again) = if on { (Look::Primary, Look::Button) } else { (Look::Button, Look::Primary) };
        let (a, b) = if on { (1, 0) } else { (0, 1) };
        button(c, kit, if on { "Next battle" } else { "Challenge" }, Act::OpenChallenge, next, action(b), 18.0);
        button(c, kit, "Play again", Act::StartBattle, again, action(a), 18.0);
        return;
    }
    if sim.online.is_some() {
        button(c, kit, "Play again", Act::AgainOnline, Look::Primary, action(0), 18.0);
        return;
    }
    let (again, other, other_label) = if ui.in_mission {
        (Act::StartMission, Act::OpenMissions, "Missions")
    } else if ui.in_training {
        (Act::StartTraining, Act::OpenMissions, "Missions")
    } else {
        (Act::Start, Act::ChangeSetup, "Change setup")
    };
    if crate::platform::WEB && world.mission().is_some_and(|r| r.result == Some(true) && crate::film::ends(r.def.key)) {
        button(c, kit, "Watch the ending", Act::Film(crate::film::ENDING), Look::Button, action(2), 18.0);
    }
    button(c, kit, other_label, other, Look::Button, action(1), 18.0);
    button(c, kit, "Play again", again, Look::Primary, action(0), 18.0);
}

/// Waits for the picture of a unit (`thumbs.rs`) and then shows it.
#[derive(Component)]
pub(super) struct Picture(Key);

pub(super) fn pictures(
    mut commands: Commands,
    thumbs: Option<ResMut<crate::thumbs::Thumbs>>,
    waiting: Query<(Entity, &Picture), Without<ImageNode>>,
) {
    let Some(mut thumbs) = thumbs else { return };
    for (e, p) in &waiting {
        if let Some(image) = thumbs.get(p.0) {
            commands.entity(e).insert(ImageNode::new(image));
        }
    }
}

/// The Generals page: the twelve down the left under their sides' colours, and beside them the
/// picked one's picture and what they do otherwise than their side.
fn generals(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui) {
    let rules = g2_rules::rules();
    header(c, kit, "Generals", Act::BackToMain);
    let Some(general) = rules.generals.get(ui.shown_general.0 as usize) else { return };
    card(c, kit, rect(64.0, 100.0, 364.0, 628.0));
    let pitch = 512.0 / rules.generals.len() as f32;
    for (i, g) in rules.generals.iter().enumerate() {
        let id = GeneralId(i as u16);
        let y = 108.0 + pitch * i as f32;
        let node = Node {
            padding: UiRect::horizontal(kit.u(12.0)),
            column_gap: kit.u(14.0),
            ..rect(74.0, y, 354.0, y + pitch - 4.0)
        };
        let on = id == ui.shown_general;
        c.spawn(clickable(kit, Act::ShowGeneral(id), Look::Row { on }, node)).with_children(|r| {
            kit.sign(r, Icon::of_general(id), 34.0, crate::hud::trim(g.faction));
            r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|t| {
                t.spawn((kit.text(g.name, 17.0, TEXT, true), LineHeight::RelativeToFont(1.15)));
                t.spawn((kit.text(faction_name(g.faction), 13.0, MUTED, false), LineHeight::RelativeToFont(1.15)));
            });
        });
    }
    card(c, kit, rect(380.0, 100.0, 1216.0, 628.0));
    portrait(c, kit, general.faction, Some(ui.shown_general), rect(400.0, 120.0, 530.0, 250.0));
    // Pictures of what only they have, from the right.
    let own = crate::dossier::own(rules, ui.shown_general);
    let left = 1196.0 - own.len() as f32 * 118.0;
    for (k, &def) in own.iter().enumerate() {
        let x = left + 8.0 + k as f32 * 118.0;
        let team = general.faction as usize;
        let node = Node {
            border_radius: kit.round(ROUND_SMALL),
            ..rect(x, 140.0, x + 110.0, 140.0 + 110.0 / crate::thumbs::ASPECT)
        };
        c.spawn((
            node,
            BackgroundColor(veil(0.09)),
            Picture(Key { def, faction: Some(general.faction), team, model: None }),
        ));
        let name = rules.def(def).name.split_once(' ').map_or("", |n| n.1);
        label(c, kit, name, rect(x - 4.0, 212.0, x + 114.0, 233.0), 12.0, MUTED, true);
    }
    strong(c, kit, general.name, rect(552.0, 118.0, left, 152.0), 26.0, TEXT);
    prose(
        c,
        kit,
        rect(552.0, 154.0, left, 256.0),
        &[(faction_name(general.faction), 14.0, MUTED, false), (general.text, 16.0, TEXT, false)],
    );
    let column = Node {
        flex_direction: FlexDirection::Column,
        row_gap: kit.u(8.0),
        overflow: Overflow::clip(),
        ..rect(400.0, 268.0, 1196.0, 622.0)
    };
    c.spawn(column).with_children(|t| {
        for (kind, what) in crate::dossier::lines(rules, ui.shown_general) {
            t.spawn(Node { column_gap: kit.u(12.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
                r.spawn(Node { width: kit.u(150.0), flex_shrink: 0.0, ..default() })
                    .with_child((kit.text(kind, 14.0, MUTED, true), LineHeight::RelativeToFont(1.25)));
                r.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..default() })
                    .with_child((kit.text(&what, 14.0, TEXT, false), LineHeight::RelativeToFont(1.25)));
            });
        }
    });
}

/// A campaign: its missions down the left, the picked one's map, briefing and objectives beside
/// them, and the difficulty to play it at. A mission opens once the one before it is won. With
/// more than one campaign to play, a field beside the title picks which.
fn missions(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, profile: &Profile, preview: Option<Handle<Image>>) {
    let rules = g2_rules::rules();
    let picked = rules.mission(ui.mission);
    header(c, kit, "Missions", Act::BackToMain);
    let listed: Vec<_> = rules.campaign(picked.campaign).collect();
    let won = listed.iter().filter(|(_, m)| profile.won(m.key)).count();
    let count = format!("{won} of {} won", listed.len());
    c.spawn(Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexEnd,
        ..rect(900.0, 34.0, 1216.0, 78.0)
    })
    .with_child(kit.text(&count, 16.0, MUTED, false));
    card(c, kit, rect(64.0, 100.0, 444.0, 628.0));
    let pitch = (512.0 / listed.len() as f32).min(64.0);
    for (i, &(id, m)) in listed.iter().enumerate() {
        let y = 108.0 + pitch * i as f32;
        let open = profile.unlocked(rules, id.0 as usize);
        let won: Vec<&str> =
            Difficulty::ALL.into_iter().filter(|&d| profile.won_at(m.key, d)).map(|d| d.name()).collect();
        let state = match (won.is_empty(), open) {
            (false, _) => format!("Won on {}", won.join(", ").to_lowercase()),
            // Short: the name stands on the same line.
            (true, true) => faction_tag(m.sides[0].faction).to_owned(),
            (true, false) => "Locked".to_owned(),
        };
        let on = id == ui.mission;
        let ink = if open { TEXT } else { FAINT };
        let node = Node {
            padding: UiRect::horizontal(kit.u(14.0)),
            column_gap: kit.u(14.0),
            ..rect(74.0, y, 434.0, y + pitch - 4.0)
        };
        c.spawn(clickable(kit, Act::PickMission(id.0), Look::Row { on }, node)).with_children(|r| {
            r.spawn(Node { width: kit.u(18.0), ..default() }).with_child(kit.text(
                &(i + 1).to_string(),
                20.0,
                if on { ACCENT } else { FAINT },
                true,
            ));
            r.spawn(Node { flex_grow: 1.0, ..default() }).with_child(kit.text(m.name, 17.0, ink, true));
            let ink = if !won.is_empty() {
                ACCENT
            } else if open {
                MUTED
            } else {
                FAINT
            };
            r.spawn(kit.text(&state, 13.0, ink, false));
        });
    }
    // The picked mission: its map, briefing, objectives, and who fights.
    card(c, kit, rect(460.0, 100.0, 1216.0, 628.0));
    strong(c, kit, picked.name, rect(484.0, 112.0, 940.0, 152.0), 26.0, TEXT);
    let told: Vec<_> =
        [(picked.briefing, 16.0, MUTED, false), ("", 8.0, MUTED, false), ("Objectives", 16.0, TEXT, true)]
            .into_iter()
            .chain(picked.objectives.iter().map(|o| (o.text, 16.0, MUTED, false)))
            .collect();
    prose(c, kit, rect(484.0, 158.0, 940.0, 622.0), &told);
    picture(c, kit, preview, rect(964.0, 120.0, 1196.0, 352.0));
    label(c, kit, &map_title(picked.map), rect(964.0, 356.0, 1196.0, 382.0), 14.0, MUTED, true);
    // Short: the column is narrow on a phone.
    let side = |s: &g2_sim::mission::Side| match s.general {
        Some(_) => side_name(Pick { faction: s.faction, general: s.general, random: false }),
        None => faction_tag(s.faction).to_owned(),
    };
    let enemy = picked.sides[1..].iter().map(|s| ui.difficulty.credits(s.credits)).sum::<i64>();
    stats(
        c,
        kit,
        (968.0, 1054.0, 1200.0),
        392.0,
        &[
            ("You", side(&picked.sides[0])),
            ("Money", format!("${}", thousands(picked.sides[0].credits))),
            ("Enemy", side(&picked.sides[1])),
            ("Money", format!("${}", thousands(enemy))),
        ],
    );
    heading(c, kit, "Difficulty", rect(968.0, 516.0, 1196.0, 542.0));
    let levels = Difficulty::ALL.map(|d| (d.name().to_owned(), Act::SetDifficulty(d), d == ui.difficulty)).into();
    combo(c, kit, ui, ui.difficulty.name(), Combo::Difficulty, levels, (964.0, 544.0, 1196.0, 584.0));
    if profile.unlocked(rules, ui.mission.0 as usize) {
        button(c, kit, "Start mission", Act::StartMission, Look::Primary, action(0), 18.0);
        if crate::platform::WEB && crate::film::briefs(picked.key) {
            button(c, kit, "Watch briefing", Act::Film(picked.key), Look::Button, action(1), 18.0);
        }
    } else {
        footnote(c, kit, "Win the mission before this one first.", MUTED);
    }
    let campaigns = rules.campaigns();
    if campaigns.len() > 1 {
        let choice =
            |&k: &Campaign| (campaign_name(k), Act::PickMission(profile.next(rules, k).0), k == picked.campaign);
        let choices = campaigns.iter().map(choice).collect();
        combo(c, kit, ui, &campaign_name(picked.campaign), Combo::Campaign, choices, (460.0, 36.0, 760.0, 76.0));
    }
}

/// The challenge: the eleven others down the left in the order the picked general meets them, and
/// beside them the one picked: who, where, with what.
fn challenge(c: &mut ChildSpawnerCommands, kit: &Kit, ui: &Ui, profile: &Profile, preview: Option<Handle<Image>>) {
    use crate::challenge::{Battle, RUNGS};
    let rules = g2_rules::rules();
    let picked = ui.battle();
    header(c, kit, "Challenge", Act::BackToMain);
    let at = |rung| Battle { rung, ..picked };
    let won = (0..RUNGS).filter(|&k| !profile.beaten(rules, at(k)).is_empty()).count();
    c.spawn(Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexEnd,
        ..rect(900.0, 34.0, 1216.0, 78.0)
    })
    .with_child(kit.text(&format!("{won} of {RUNGS} won"), 16.0, MUTED, false));
    card(c, kit, rect(64.0, 100.0, 444.0, 628.0));
    let pitch = 512.0 / RUNGS as f32;
    for k in 0..RUNGS {
        let y = 108.0 + pitch * k as f32;
        let (foe, open) = (at(k).opponent(rules), profile.open(rules, at(k)));
        let general = rules.general(foe);
        let won: Vec<&str> = profile.beaten(rules, at(k)).into_iter().map(|d| d.name()).collect();
        let (state, ink) = match (won.is_empty(), open) {
            (false, _) => (format!("Won on {}", won.join(", ").to_lowercase()), ACCENT),
            (true, true) => (faction_name(general.faction).to_owned(), MUTED),
            (true, false) => ("Locked".to_owned(), FAINT),
        };
        let node = Node {
            padding: UiRect::horizontal(kit.u(12.0)),
            column_gap: kit.u(14.0),
            ..rect(74.0, y, 434.0, y + pitch - 4.0)
        };
        c.spawn(clickable(kit, Act::PickBattle(k), Look::Row { on: k == ui.rung }, node)).with_children(|r| {
            let tint = if open { crate::hud::trim(general.faction) } else { FAINT };
            kit.sign(r, Icon::of_general(foe), 34.0, tint);
            r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|t| {
                let name = kit.text(general.name, 17.0, if open { TEXT } else { FAINT }, true);
                t.spawn((name, LineHeight::RelativeToFont(1.15)));
                t.spawn((kit.text(&state, 13.0, ink, false), LineHeight::RelativeToFont(1.15)));
            });
        });
    }
    card(c, kit, rect(460.0, 100.0, 1216.0, 628.0));
    let foe = picked.opponent(rules);
    let general = rules.general(foe);
    portrait(c, kit, general.faction, Some(foe), rect(484.0, 120.0, 604.0, 240.0));
    strong(c, kit, general.name, rect(624.0, 118.0, 940.0, 154.0), 26.0, TEXT);
    label(c, kit, faction_name(general.faction), rect(624.0, 154.0, 940.0, 178.0), 14.0, MUTED, false);
    prose(c, kit, rect(624.0, 180.0, 940.0, 246.0), &[(&format!("“{}”", picked.word(rules)), 16.0, ACCENT, false)]);
    let mut told = vec![(general.text.to_owned(), 16.0, TEXT, false), (String::new(), 8.0, MUTED, false)];
    told.extend(
        crate::dossier::lines(rules, foe)
            .into_iter()
            .map(|(kind, what)| (format!("{kind}: {what}"), 14.0, MUTED, false)),
    );
    let told: Vec<_> = told.iter().map(|(s, size, ink, bold)| (s.as_str(), *size, *ink, *bold)).collect();
    prose(c, kit, rect(484.0, 256.0, 940.0, 622.0), &told);
    picture(c, kit, preview, rect(964.0, 120.0, 1196.0, 352.0));
    label(c, kit, &map_title(picked.map(rules)), rect(964.0, 356.0, 1196.0, 382.0), 14.0, MUTED, true);
    let [mine, theirs] = picked.credits().map(|m| format!("${}", thousands(m)));
    stats(c, kit, (968.0, 1100.0, 1200.0), 384.0, &[("Your money", mine), ("Theirs", theirs)]);
    heading(c, kit, "Your general", rect(968.0, 442.0, 1196.0, 468.0));
    let me = |i: usize| GeneralId(i as u16);
    let all = rules.generals.iter().enumerate();
    let all = all.map(|(i, g)| (g.name.to_owned(), Act::PickChallenger(me(i)), me(i) == ui.challenger)).collect();
    let mine = rules.general(ui.challenger).name;
    combo(c, kit, ui, mine, Combo::Challenger, all, (964.0, 470.0, 1196.0, 510.0));
    heading(c, kit, "Difficulty", rect(968.0, 516.0, 1196.0, 542.0));
    let levels = Difficulty::ALL.map(|d| (d.name().to_owned(), Act::SetDifficulty(d), d == ui.difficulty)).into();
    combo(c, kit, ui, ui.difficulty.name(), Combo::Difficulty, levels, (964.0, 544.0, 1196.0, 584.0));
    if profile.open(rules, picked) {
        button(c, kit, "Start battle", Act::StartBattle, Look::Primary, action(0), 18.0);
    } else {
        footnote(c, kit, "Beat the one before first.", MUTED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canvas fits every window whole, fills it one way, and only a phone gets bigger type.
    #[test]
    fn the_canvas_fits_every_window() {
        for (w, h) in
            [(1280.0, 720.0), (1920.0, 1080.0), (1024.0, 768.0), (2560.0, 1080.0), (844.0, 390.0), (568.0, 320.0)]
        {
            let fit = Fit::new(Vec2::new(w, h));
            let (across, down) = (h * fit.height * 16.0 / 9.0, h * fit.height);
            assert!(across <= w * 1.001 && down <= h * 1.001, "{w}x{h}: a canvas of {across}x{down}");
            assert!(across >= w * 0.998 || down >= h * 0.998, "{w}x{h}: a canvas of {across}x{down} leaves room");
            assert_eq!(fit.small, h < crate::hud::COMPACT, "{w}x{h}");
        }
        assert_eq!(Fit::new(Vec2::ZERO), Fit::default(), "a window not there yet");
    }
}

//! User settings, stored in `config.toml` by craft-settings: window geometry, the theme
//! (docs/themes.md section 5), the ribbon state, and the recent list. Every section uses
//! `#[serde(default)]`, so a missing or damaged key falls back to its default instead of
//! failing the load.

use notecraft_engine::recent::{RecentKind, Recents};
use notecraft_engine::view::{RibbonLayout, RibbonShow};
use notecraft_engine::{default_pen_tools, PenTool, MAX_PEN_TOOLS};
use notecraft_markdown::{markup, SavedOverride, SavedTag, SavedTags, TagSet};
use notecraft_ui_egui::themes::{Mode, Preset};
use serde::{Deserialize, Serialize};

/// Smallest window, in points (build_plan/02 PR 0.1).
pub const MIN_SIZE: [f32; 2] = [800.0, 600.0];
/// Largest restored size or position, in points. Anything beyond is treated as damaged.
const MAX_COORD: f32 = 16_384.0;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Prefs {
    pub window: WindowPrefs,
    pub theme: ThemePrefs,
    pub ribbon: RibbonPrefs,
    pub recent: RecentPrefs,
    pub colors: ColorPrefs,
    pub draw: DrawPrefs,
    pub tags: TagPrefs,
    pub links: LinkPrefs,
    pub history: HistoryPrefs,
    pub snap: SnapPrefs,
    pub spelling: SpellingPrefs,
    pub quick_access: QuickAccessPrefs,
    pub whats_new: WhatsNewPrefs,
}

/// Page versions (`[history]` in `config.toml`): how many versions NoteCraft keeps per page, how
/// often it keeps one, and the name recorded as the author of what you save. A value of the
/// wrong type is read as the default; a number outside the bounds is moved into them.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct HistoryPrefs {
    /// Versions kept per page, 1 to 500 (default 50).
    #[serde(deserialize_with = "lenient_keep")]
    pub keep: u32,
    /// Minutes between two versions of one page, 1 to 1440 (default 10).
    #[serde(deserialize_with = "lenient_interval")]
    pub interval_minutes: u32,
    /// The name shown as the author of your versions. Empty (the default) uses the name of
    /// the signed-in operating system user.
    #[serde(deserialize_with = "lenient_text")]
    pub author: String,
}

/// Versions kept per page unless the settings say otherwise.
pub const DEFAULT_KEEP: u32 = 50;
/// Minutes between two versions of a page unless the settings say otherwise.
pub const DEFAULT_INTERVAL_MINUTES: u32 = 10;

impl Default for HistoryPrefs {
    fn default() -> Self {
        Self {
            keep: DEFAULT_KEEP,
            interval_minutes: DEFAULT_INTERVAL_MINUTES,
            author: String::new(),
        }
    }
}

/// An integer from a settings value, or `None` for anything else.
fn lenient_number<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        Number(i64),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Any::deserialize(deserializer)? {
        Any::Number(n) => Some(n),
        Any::Other(_) => None,
    })
}

fn lenient_keep<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(lenient_number(deserializer)?.map_or(DEFAULT_KEEP, |n| n.clamp(1, 500) as u32))
}

fn lenient_interval<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(lenient_number(deserializer)?.map_or(DEFAULT_INTERVAL_MINUTES, |n| n.clamp(1, 1440) as u32))
}

fn lenient_text<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Any::deserialize(deserializer)? {
        Any::Text(text) => text,
        Any::Other(_) => String::new(),
    })
}

impl HistoryPrefs {
    /// Seconds between two versions of one page.
    pub fn interval_secs(&self) -> i64 {
        i64::from(self.interval_minutes) * 60
    }

    /// The author name to record: the one set here, else `os_user` (the name of the signed-in
    /// operating system user), else none.
    pub fn author_name(&self, os_user: Option<&str>) -> Option<String> {
        let set = self.author.trim();
        if !set.is_empty() {
            return Some(set.to_owned());
        }
        os_user
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    }
}

/// The name of the signed-in operating system user, from `USER` (macOS and Linux) or
/// `USERNAME` (Windows).
pub fn os_user() -> Option<String> {
    os_user_from(|key| std::env::var(key).ok())
}

fn os_user_from(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["USER", "USERNAME"]
        .iter()
        .filter_map(|key| var(key))
        .map(|name| name.trim().to_owned())
        .find(|name| !name.is_empty())
}

/// Snapping while objects are dragged (View > Snap to Grid and Alignment Guides). A value of
/// the wrong type is read as the default.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct SnapPrefs {
    /// Snap to the rule lines or grid of the page (default off).
    #[serde(deserialize_with = "lenient_false")]
    pub grid: bool,
    /// Snap to nearby objects and show guides (default on).
    #[serde(deserialize_with = "lenient_true")]
    pub guides: bool,
}

impl Default for SnapPrefs {
    fn default() -> Self {
        Self {
            grid: false,
            guides: true,
        }
    }
}

impl SnapPrefs {
    /// Record the session's settings; leaves them alone when nothing changed.
    pub fn observe(&mut self, grid: bool, guides: bool) {
        if self.grid != grid {
            self.grid = grid;
        }
        if self.guides != guides {
            self.guides = guides;
        }
    }
}

/// The Quick Access Toolbar (`[quick_access] commands = [...]`): command ids in order. Absent
/// means the default toolbar; an empty list is an empty toolbar. A value of the wrong type is
/// read as absent, non-text entries in the list are dropped, and the engine drops unknown ids
/// and duplicates and caps the length.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct QuickAccessPrefs {
    #[serde(
        deserialize_with = "lenient_commands",
        skip_serializing_if = "Option::is_none"
    )]
    pub commands: Option<Vec<String>>,
    /// `below_ribbon = true`: the toolbar is shown below the ribbon. Off (above) by default; a
    /// value of the wrong type is read as off.
    #[serde(deserialize_with = "lenient_false", skip_serializing_if = "is_false")]
    pub below_ribbon: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl QuickAccessPrefs {
    /// Record where the toolbar is shown; leaves the setting alone when nothing changed.
    pub fn observe_below(&mut self, below: bool) {
        if self.below_ribbon != below {
            self.below_ribbon = below;
        }
    }

    /// The saved list for the session's toolbar; `None` when it is the default one.
    pub fn observe(&mut self, commands: &[String]) {
        let default = notecraft_engine::quick_access::DEFAULTS;
        let is_default = commands.len() == default.len()
            && commands
                .iter()
                .zip(default)
                .all(|(have, want)| have == want);
        let wanted = (!is_default).then(|| commands.to_vec());
        if self.commands != wanted {
            self.commands = wanted;
        }
    }
}

fn lenient_commands<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        List(Vec<Item>),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Any::deserialize(deserializer)? {
        Any::List(items) => Some(
            items
                .into_iter()
                .filter_map(|item| match item {
                    Item::Text(text) => Some(text),
                    Item::Other(_) => None,
                })
                .collect(),
        ),
        Any::Other(_) => None,
    })
}

/// Spell checking settings. `enabled` (default on) underlines misspelled words
/// (`review.spelling`). A value of the wrong type is read as the default. The user dictionary
/// is a separate file, `user-dictionary.txt`, in the settings folder.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct SpellingPrefs {
    #[serde(deserialize_with = "lenient_true")]
    pub enabled: bool,
}

impl Default for SpellingPrefs {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl SpellingPrefs {
    /// Record the session's setting.
    pub fn observe(&mut self, on: bool) {
        if self.enabled != on {
            self.enabled = on;
        }
    }
}

/// Page link settings. `update_on_rename` (default on) rewrites links when a page is renamed or
/// moved in NoteCraft. A value of the wrong type is read as the default.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct LinkPrefs {
    #[serde(deserialize_with = "lenient_true")]
    pub update_on_rename: bool,
}

impl Default for LinkPrefs {
    fn default() -> Self {
        Self {
            update_on_rename: true,
        }
    }
}

fn lenient_true<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        Flag(bool),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Any::deserialize(deserializer)? {
        Any::Flag(flag) => flag,
        Any::Other(_) => true,
    })
}

fn lenient_false<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        Flag(bool),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Any::deserialize(deserializer)? {
        Any::Flag(flag) => flag,
        Any::Other(_) => false,
    })
}

impl LinkPrefs {
    /// Record the session's setting; leaves it alone when nothing changed.
    pub fn observe(&mut self, on: bool) {
        if self.update_on_rename != on {
            self.update_on_rename = on;
        }
    }
}

/// Which version's What's New dialog the user has already been shown. Stored as text; a value
/// of the wrong type is read as "never shown" instead of failing the file.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct WhatsNewPrefs {
    #[serde(deserialize_with = "lenient_string")]
    pub seen_version: String,
}

fn lenient_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Any::deserialize(deserializer)? {
        Any::Text(text) => text,
        Any::Other(_) => String::new(),
    })
}

impl WhatsNewPrefs {
    /// Decide whether What's New opens at this launch, and if so record that `version` was
    /// shown (so a crash right after does not show it again). `allowed` is false for runs
    /// that must never show it: the control channel, and runs with no settings folder
    /// (agent and test runs) where nothing could be remembered. Not allowed leaves the
    /// record alone.
    pub fn take_launch_slot(&mut self, version: &str, allowed: bool) -> bool {
        if !allowed
            || !notecraft_engine::whats_new::should_show_at_launch(&self.seen_version, version)
        {
            return false;
        }
        version.trim().clone_into(&mut self.seen_version);
        true
    }
}

/// The color menus' Recent Colors, newest first, as `#RRGGBB` or `#RRGGBBAA`. The front end
/// drops anything that is not a color when it restores them.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct ColorPrefs {
    pub recent: Vec<String>,
}

impl ColorPrefs {
    /// Record the current list; leaves it alone when nothing changed.
    pub fn observe(&mut self, recent: &[String]) {
        if self.recent != recent {
            self.recent = recent.to_vec();
        }
    }
}

/// The Draw tab's pens and highlighters. `tools` is `None` until the user changes the list,
/// which keeps the built-in set (and any later change to it) for people who never touched it.
/// Kinds and colors are strings, so an entry from a newer version that does not parse is
/// dropped instead of failing the file.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct DrawPrefs {
    pub tools: Option<Vec<ToolPref>>,
    /// The rule style new pages start with (Always Create Pages with Rule Lines): a
    /// `view.rule_lines` id, or `none`. An id this version does not know is read as `none`.
    pub new_page_rules: String,
    /// Draw > Ink to Shape is on. A value of the wrong type is read as off.
    #[serde(deserialize_with = "lenient_false")]
    pub ink_to_shape: bool,
    /// Draw > Draw with Touch is on: one finger draws instead of panning. Off by default, as
    /// in OneNote on a device with a pen. A value of the wrong type is read as off.
    #[serde(deserialize_with = "lenient_false")]
    pub draw_with_touch: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct ToolPref {
    /// `pen` or `highlighter`.
    pub kind: String,
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub color: String,
    /// Width in points.
    pub width: f32,
    /// A texture id (`pencil`, `rainbow`, ...); empty for a plain pen. One this version does
    /// not know is read as a plain pen in the saved color.
    pub texture: String,
}

impl Default for ToolPref {
    fn default() -> Self {
        Self {
            kind: "pen".to_owned(),
            color: "#000000".to_owned(),
            width: 1.0,
            texture: String::new(),
        }
    }
}

impl DrawPrefs {
    /// The saved rule style for new pages; `none` when never set.
    pub fn default_rules(&self) -> &str {
        if self.new_page_rules.is_empty() {
            "none"
        } else {
            &self.new_page_rules
        }
    }

    /// Record whether Ink to Shape is on; leaves it alone when nothing changed.
    pub fn observe_ink_to_shape(&mut self, on: bool) {
        if self.ink_to_shape != on {
            self.ink_to_shape = on;
        }
    }

    /// Record whether Draw with Touch is on; leaves it alone when nothing changed.
    pub fn observe_draw_with_touch(&mut self, on: bool) {
        if self.draw_with_touch != on {
            self.draw_with_touch = on;
        }
    }

    /// Record the session's rule style for new pages; leaves it alone when nothing changed.
    pub fn observe_rules(&mut self, id: &str) {
        if self.default_rules() != id {
            self.new_page_rules = id.to_owned();
        }
    }

    /// The saved tools, with bad entries dropped and the count capped; the built-in set when
    /// the list was never changed.
    pub fn tools(&self) -> Vec<PenTool> {
        match &self.tools {
            None => default_pen_tools(),
            Some(saved) => saved
                .iter()
                .filter_map(|t| PenTool::from_saved(&t.kind, &t.color, t.width, &t.texture))
                .take(MAX_PEN_TOOLS)
                .collect(),
        }
    }

    /// Record the session's list; leaves it alone when nothing changed. A list equal to the
    /// built-in set is stored as `None`.
    pub fn observe(&mut self, tools: &[PenTool]) {
        if self.tools().as_slice() == tools {
            return;
        }
        self.tools = if tools == default_pen_tools().as_slice() {
            None
        } else {
            Some(
                tools
                    .iter()
                    .map(|tool| {
                        let (kind, color, width, texture) = tool.to_saved();
                        ToolPref {
                            kind: kind.to_owned(),
                            color,
                            width,
                            texture: texture.to_owned(),
                        }
                    })
                    .collect(),
            )
        };
    }
}

/// The custom note tags of the Customize Tags dialog. Icons and colors are strings, so an entry
/// from a newer version that does not parse falls back (an unknown icon becomes the dot, a bad
/// color is dropped) instead of failing the file; the engine drops entries with a bad slug or
/// name.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TagPrefs {
    pub custom: Vec<TagPref>,
    /// Changes to default tags, only the fields that differ from the built-in value.
    pub overrides: Vec<TagOverridePref>,
    /// Slugs of the tags in the gallery, in order; empty is the built-in order.
    pub order: Vec<String>,
    /// Slugs of default tags taken out of the gallery.
    pub hidden: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TagPref {
    /// What is stored after the `#`.
    pub slug: String,
    pub name: String,
    pub icon: String,
    /// `#RRGGBB`, or empty for none.
    pub font_color: String,
    pub highlight: String,
}

/// A change to a default tag. An empty field is not changed (the built-in value applies); a
/// color is `#RRGGBB`, or `none` for no color.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TagOverridePref {
    pub slug: String,
    pub name: String,
    pub icon: String,
    pub font_color: String,
    pub highlight: String,
}

/// An override color: unchanged (empty or damaged), cleared (`none`), or a color.
fn override_color(text: &str) -> Option<Option<u32>> {
    if text.trim().eq_ignore_ascii_case("none") {
        return Some(None);
    }
    markup::color_value(text).map(Some)
}

fn override_color_text(color: Option<Option<u32>>) -> String {
    match color {
        None => String::new(),
        Some(None) => "none".to_owned(),
        Some(Some(rgb)) => markup::color_text(rgb),
    }
}

impl TagPrefs {
    fn saved(&self) -> SavedTags {
        SavedTags {
            custom: self
                .custom
                .iter()
                .map(|t| SavedTag {
                    slug: t.slug.clone(),
                    name: t.name.clone(),
                    icon: t.icon.clone(),
                    font_color: markup::color_value(&t.font_color),
                    highlight: markup::color_value(&t.highlight),
                })
                .collect(),
            overrides: self
                .overrides
                .iter()
                .map(|o| SavedOverride {
                    slug: o.slug.clone(),
                    name: (!o.name.trim().is_empty()).then(|| o.name.clone()),
                    icon: (!o.icon.trim().is_empty()).then(|| o.icon.clone()),
                    font_color: override_color(&o.font_color),
                    highlight: override_color(&o.highlight),
                })
                .collect(),
            order: self.order.clone(),
            hidden: self.hidden.clone(),
        }
    }

    /// The gallery: the default tags with the saved changes, hiding, and order, plus the saved
    /// custom tags. Damaged entries are dropped one by one.
    pub fn tag_set(&self) -> TagSet {
        TagSet::restore(&self.saved())
    }

    /// Record the session's gallery; leaves the entries alone when nothing changed.
    pub fn observe(&mut self, set: &TagSet) {
        if self.tag_set() == *set {
            return;
        }
        let color = |c: Option<u32>| c.map(markup::color_text).unwrap_or_default();
        let saved = set.to_saved_all();
        self.custom = saved
            .custom
            .into_iter()
            .map(|t| TagPref {
                slug: t.slug,
                name: t.name,
                icon: t.icon,
                font_color: color(t.font_color),
                highlight: color(t.highlight),
            })
            .collect();
        self.overrides = saved
            .overrides
            .into_iter()
            .map(|o| TagOverridePref {
                slug: o.slug,
                name: o.name.unwrap_or_default(),
                icon: o.icon.unwrap_or_default(),
                font_color: override_color_text(o.font_color),
                highlight: override_color_text(o.highlight),
            })
            .collect();
        self.order = saved.order;
        self.hidden = saved.hidden;
    }
}

/// The recent notebooks and pages, newest first. Kinds are strings so an unknown kind (from
/// a newer version) drops that entry instead of failing the file; the engine checks the
/// paths again on restore.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct RecentPrefs {
    pub items: Vec<RecentEntry>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct RecentEntry {
    pub kind: String,
    pub path: String,
}

impl RecentPrefs {
    /// The saved list, with bad entries dropped.
    pub fn recents(&self) -> Recents {
        Recents::from_items(self.items.iter().filter_map(|entry| {
            RecentKind::from_id(&entry.kind).map(|kind| (kind, entry.path.clone()))
        }))
    }

    /// Record the session's list; leaves the entries alone when nothing changed.
    pub fn observe(&mut self, recents: &Recents) {
        let items: Vec<RecentEntry> = recents
            .items()
            .iter()
            .map(|item| RecentEntry {
                kind: item.kind.id().to_owned(),
                path: item.path.clone(),
            })
            .collect();
        if self.items != items {
            self.items = items;
        }
    }
}

/// The ribbon's layout and show mode (Ribbon Display Options), kept across runs as in
/// OneNote. Strings, so an unknown value falls back to the default. `collapsed` is the older
/// setting: it is read when `show` is missing and kept in step so an older build still opens
/// the ribbon the way it was left.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct RibbonPrefs {
    pub collapsed: bool,
    pub layout: String,
    pub show: String,
}

impl RibbonPrefs {
    pub fn layout(&self) -> RibbonLayout {
        RibbonLayout::from_id(&self.layout).unwrap_or_default()
    }

    pub fn show(&self) -> RibbonShow {
        match RibbonShow::from_id(&self.show) {
            Some(show) => show,
            None if self.collapsed => RibbonShow::TabsOnly,
            None => RibbonShow::default(),
        }
    }

    /// Record the current layout and show mode; leaves the strings alone when nothing
    /// changed.
    pub fn observe(&mut self, layout: RibbonLayout, show: RibbonShow) {
        if self.layout != layout.id() {
            layout.id().clone_into(&mut self.layout);
        }
        if self.show != show.id() {
            show.id().clone_into(&mut self.show);
        }
        let collapsed = show == RibbonShow::TabsOnly;
        if self.collapsed != collapsed {
            self.collapsed = collapsed;
        }
    }
}

impl craft_settings::Settings for Prefs {
    const APP_ID: &'static str = "notecraft";
    const SCHEMA_VERSION: u32 = 1;
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct WindowPrefs {
    pub width: f32,
    pub height: f32,
    /// Outer position of the window; None lets the OS place it.
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub maximized: bool,
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 800.0,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

impl WindowPrefs {
    /// The size to open with: the saved size, clamped to sane bounds.
    pub fn size(&self) -> [f32; 2] {
        let clamp = |v: f32, min: f32| {
            if v.is_finite() {
                v.clamp(min, MAX_COORD)
            } else {
                min
            }
        };
        [
            clamp(self.width, MIN_SIZE[0]),
            clamp(self.height, MIN_SIZE[1]),
        ]
    }

    /// The position to open at, if one was saved and looks plausible.
    pub fn position(&self) -> Option<[f32; 2]> {
        let ok = |v: f32| v.is_finite() && v.abs() <= MAX_COORD;
        match (self.x, self.y) {
            (Some(x), Some(y)) if ok(x) && ok(y) => Some([x, y]),
            _ => None,
        }
    }

    /// Record what the OS reports about the window. Minimized frames change nothing, and a
    /// maximized window keeps its last normal size so un-maximizing restores it.
    pub fn observe(&mut self, info: &egui::ViewportInfo) {
        if info.minimized == Some(true) {
            return;
        }
        if info.maximized == Some(true) {
            self.maximized = true;
            return;
        }
        self.maximized = false;
        if let Some(inner) = info.inner_rect {
            self.width = inner.width().round();
            self.height = inner.height().round();
        }
        if let Some(outer) = info.outer_rect {
            self.x = Some(outer.min.x.round());
            self.y = Some(outer.min.y.round());
        }
    }
}

/// `theme.preset` and `theme.mode`. Kept as strings so an unknown value (a newer version's
/// preset, a typo) falls back to the default instead of failing the whole file.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct ThemePrefs {
    pub preset: String,
    pub mode: String,
}

impl Default for ThemePrefs {
    fn default() -> Self {
        Self {
            preset: Preset::default().id().to_owned(),
            mode: Mode::default().id().to_owned(),
        }
    }
}

impl ThemePrefs {
    pub fn preset(&self) -> Preset {
        Preset::from_id(&self.preset).unwrap_or_default()
    }

    pub fn mode(&self) -> Mode {
        Mode::from_id(&self.mode).unwrap_or_default()
    }

    /// Record the current theme; leaves the strings alone when nothing changed.
    pub fn observe(&mut self, preset: Preset, mode: Mode) {
        if self.preset != preset.id() {
            preset.id().clone_into(&mut self.preset);
        }
        if self.mode != mode.id() {
            mode.id().clone_into(&mut self.mode);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn history_settings_default_clamp_and_ignore_bad_values() {
        let none: Prefs = toml::from_str("").unwrap();
        assert_eq!(none.history, HistoryPrefs::default());
        assert_eq!((none.history.keep, none.history.interval_minutes), (50, 10));
        let set: Prefs = toml::from_str(
            "[history]\nkeep = 120\ninterval_minutes = 30\nauthor = \"Sam Rivera\"\n",
        )
        .unwrap();
        assert_eq!(set.history.keep, 120);
        assert_eq!(set.history.interval_secs(), 1800);
        assert_eq!(
            set.history.author_name(Some("sam")).as_deref(),
            Some("Sam Rivera")
        );
        // Out of range moves into 1 to 500 and 1 to 1440.
        let wild: Prefs =
            toml::from_str("[history]\nkeep = 99999\ninterval_minutes = 0\n").unwrap();
        assert_eq!((wild.history.keep, wild.history.interval_minutes), (500, 1));
        let low: Prefs =
            toml::from_str("[history]\nkeep = -4\ninterval_minutes = 99999\n").unwrap();
        assert_eq!((low.history.keep, low.history.interval_minutes), (1, 1440));
        // The wrong type is the default.
        let odd: Prefs =
            toml::from_str("[history]\nkeep = \"lots\"\ninterval_minutes = true\nauthor = 7\n")
                .unwrap();
        assert_eq!(odd.history, HistoryPrefs::default());
        // It survives a round trip.
        let text = toml::to_string(&set).unwrap();
        assert_eq!(toml::from_str::<Prefs>(&text).unwrap().history, set.history);
    }

    #[test]
    fn the_author_is_the_setting_or_the_os_user() {
        let blank = HistoryPrefs::default();
        assert_eq!(blank.author_name(Some("  ada ")).as_deref(), Some("ada"));
        assert_eq!(blank.author_name(Some("  ")), None);
        assert_eq!(blank.author_name(None), None);
        let named = HistoryPrefs {
            author: " Grace ".to_owned(),
            ..HistoryPrefs::default()
        };
        assert_eq!(named.author_name(Some("ada")).as_deref(), Some("Grace"));
        // USER first, then USERNAME; empty values are skipped.
        let env = |key: &str| match key {
            "USER" => Some(String::new()),
            "USERNAME" => Some("win user".to_owned()),
            _ => None,
        };
        assert_eq!(os_user_from(env).as_deref(), Some("win user"));
        assert_eq!(os_user_from(|_| None), None);
    }

    use super::*;

    #[test]
    fn snap_settings_round_trip_and_bad_values_fall_back() {
        let mut prefs = Prefs::default();
        assert!(!prefs.snap.grid && prefs.snap.guides);
        prefs.snap.observe(true, false);
        let back: Prefs = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert!(back.snap.grid && !back.snap.guides);
        let bad: Prefs = toml::from_str("[snap]\ngrid = \"x\"\nguides = 4\n").unwrap();
        assert!(!bad.snap.grid && bad.snap.guides);
    }

    #[test]
    fn the_quick_access_toolbar_round_trips_and_reads_leniently() {
        let mut prefs = Prefs::default();
        assert_eq!(prefs.quick_access.commands, None);
        let defaults: Vec<String> = notecraft_engine::quick_access::DEFAULTS
            .iter()
            .map(|id| (*id).to_owned())
            .collect();
        prefs.quick_access.observe(&defaults);
        assert_eq!(
            prefs.quick_access.commands, None,
            "the default is not saved"
        );
        let edited = vec!["page.new".to_owned(), "edit.undo".to_owned()];
        prefs.quick_access.observe(&edited);
        let back: Prefs = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(
            back.quick_access.commands.as_deref(),
            Some(edited.as_slice())
        );
        // An emptied toolbar is kept as empty.
        prefs.quick_access.observe(&[]);
        let back: Prefs = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(back.quick_access.commands, Some(Vec::new()));
        // Damaged values: the wrong type is absent, bad entries are dropped.
        for text in [
            "[quick_access]\ncommands = 7\n",
            "[quick_access]\ncommands = \"edit.undo\"\n",
            "[quick_access]\n",
        ] {
            let bad: Prefs = toml::from_str(text).unwrap();
            assert_eq!(bad.quick_access.commands, None, "{text}");
        }
        let mixed: Prefs =
            toml::from_str("[quick_access]\ncommands = [\"page.new\", 4, [1], \"edit.redo\"]\n")
                .unwrap();
        assert_eq!(
            mixed.quick_access.commands,
            Some(vec!["page.new".to_owned(), "edit.redo".to_owned()])
        );
        // Control items (a box or color picker) are plain ids in the list and survive.
        let controls = vec!["control:font_size".to_owned(), "edit.undo".to_owned()];
        prefs.quick_access.observe(&controls);
        let back: Prefs = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(
            back.quick_access.commands.as_deref(),
            Some(controls.as_slice())
        );
    }

    #[test]
    fn the_toolbar_position_round_trips_and_a_bad_value_reads_as_above() {
        let mut prefs = Prefs::default();
        assert!(!prefs.quick_access.below_ribbon);
        assert!(!toml::to_string(&prefs).unwrap().contains("below_ribbon"));
        prefs.quick_access.observe_below(true);
        let back: Prefs = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert!(back.quick_access.below_ribbon);
        prefs.quick_access.observe_below(false);
        let back: Prefs = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert!(!back.quick_access.below_ribbon);
        for text in [
            "[quick_access]\nbelow_ribbon = 3\n",
            "[quick_access]\nbelow_ribbon = \"yes\"\n",
            "[quick_access]\n",
        ] {
            let bad: Prefs = toml::from_str(text).unwrap();
            assert!(!bad.quick_access.below_ribbon, "{text}");
        }
        let on: Prefs = toml::from_str("[quick_access]\nbelow_ribbon = true\n").unwrap();
        assert!(on.quick_access.below_ribbon);
        assert_eq!(on.quick_access.commands, None);
    }

    #[test]
    fn whats_new_opens_on_the_first_launch_and_records_the_version() {
        let mut prefs = Prefs::default();
        assert!(prefs.whats_new.take_launch_slot("0.0.2", true));
        assert_eq!(prefs.whats_new.seen_version, "0.0.2");
        // It survives the settings file, so the next launch of the same version is quiet.
        let text = toml::to_string(&prefs).unwrap();
        let mut back: Prefs = toml::from_str(&text).unwrap();
        assert!(!back.whats_new.take_launch_slot("0.0.2", true));
        // A newer version shows it once more; a downgrade does too.
        assert!(back.whats_new.take_launch_slot("0.0.3", true));
        assert!(!back.whats_new.take_launch_slot("0.0.3", true));
        assert!(back.whats_new.take_launch_slot("0.0.2", true));
        assert_eq!(back.whats_new.seen_version, "0.0.2");
    }

    #[test]
    fn whats_new_survives_a_damaged_stored_value() {
        for text in [
            "[whats_new]\nseen_version = 7\n",
            "[whats_new]\nseen_version = [1, 2]\n",
            "[whats_new]\nseen_version = \"\"\n",
            "[whats_new]\nseen_version = \"not a version at all\"\n",
            "[whats_new]\n",
        ] {
            let mut prefs: Prefs = toml::from_str(text).unwrap();
            assert!(prefs.whats_new.take_launch_slot("0.0.2", true), "{text}");
            assert_eq!(prefs.whats_new.seen_version, "0.0.2");
        }
        // Other settings in the same file are not lost to the damaged key.
        let prefs: Prefs =
            toml::from_str("[whats_new]\nseen_version = 7\n[theme]\nmode = \"dark\"\n").unwrap();
        assert_eq!(prefs.theme.mode, "dark");
    }

    #[test]
    fn whats_new_never_opens_when_not_allowed() {
        let mut prefs = Prefs::default();
        assert!(!prefs.whats_new.take_launch_slot("0.0.2", false));
        assert_eq!(prefs.whats_new.seen_version, "");
    }

    #[test]
    fn the_pen_list_is_saved_only_when_changed_and_restores_bounded() {
        let mut prefs = DrawPrefs::default();
        assert_eq!(prefs.tools(), default_pen_tools());
        prefs.observe(&default_pen_tools());
        assert_eq!(prefs.tools, None);
        let mut edited = default_pen_tools();
        edited.pop();
        edited.push(PenTool::from_saved("pen", "#E36C09", 3.5, "").unwrap());
        prefs.observe(&edited);
        assert!(prefs.tools.is_some());
        assert_eq!(prefs.tools(), edited);
        // It survives the settings file.
        let text = toml::to_string(&Prefs {
            draw: prefs.clone(),
            ..Prefs::default()
        })
        .unwrap();
        let back: Prefs = toml::from_str(&text).unwrap();
        assert_eq!(back.draw.tools(), edited);
        // Putting the built-in set back stores nothing.
        prefs.observe(&default_pen_tools());
        assert_eq!(prefs.tools, None);
        // An emptied list is kept as empty, not replaced by the defaults.
        prefs.observe(&[]);
        assert_eq!(prefs.tools(), Vec::new());
    }

    #[test]
    fn custom_tags_are_saved_and_damaged_ones_dropped() {
        let mut prefs = TagPrefs::default();
        assert_eq!(prefs.tag_set(), TagSet::default());
        let mut set = TagSet::default();
        set.add_custom(
            "Errand",
            notecraft_markdown::TagIcon::Pin,
            Some(0x112233),
            None,
        )
        .unwrap();
        prefs.observe(&set);
        assert_eq!(prefs.custom.len(), 1);
        assert_eq!(prefs.custom[0].font_color, "#112233");
        assert_eq!(prefs.custom[0].highlight, "");
        assert_eq!(prefs.tag_set(), set);
        // Back to the defaults clears the list.
        prefs.observe(&TagSet::default());
        assert!(prefs.custom.is_empty());
        // A hand-edited file: bad entries go, the rest stay, and the file still loads.
        let text = r##"
            [[custom]]
            slug = "ok"
            name = "Fine"
            icon = "no-such-icon"
            font_color = "red"
            [[custom]]
            slug = "9bad"
            name = "Bad slug"
        "##;
        let loaded: TagPrefs = toml::from_str(text).unwrap_or_default();
        let set = loaded.tag_set();
        assert_eq!(set.custom_count(), 1);
        let tag = set.get("ok").unwrap();
        assert_eq!(tag.icon, notecraft_markdown::TagIcon::Dot);
        assert_eq!(tag.font_color, None);
    }

    #[test]
    fn default_tag_changes_hiding_and_order_round_trip_and_store_only_differences() {
        use notecraft_markdown::{MoveDir, TagIcon};
        let mut prefs = TagPrefs::default();
        let mut set = TagSet::default();
        set.edit(
            "idea",
            Some("Thought"),
            Some(TagIcon::Heart),
            Some(Some(0x112233)),
            None,
        )
        .unwrap();
        set.edit("remember", None, None, None, Some(None)).unwrap();
        set.hide("password").unwrap();
        set.add_custom("Errand", TagIcon::Pin, None, None).unwrap();
        for _ in 0..3 {
            set.move_tag("errand", MoveDir::Up).unwrap();
        }
        prefs.observe(&set);
        // Only the fields that differ are stored.
        assert_eq!(prefs.overrides.len(), 2);
        let idea = &prefs.overrides[1];
        assert_eq!(
            (idea.slug.as_str(), idea.name.as_str(), idea.icon.as_str()),
            ("idea", "Thought", "heart")
        );
        assert_eq!(
            (idea.font_color.as_str(), idea.highlight.as_str()),
            ("#112233", "")
        );
        let remember = &prefs.overrides[0];
        assert_eq!(remember.name, "");
        assert_eq!(
            (remember.font_color.as_str(), remember.highlight.as_str()),
            ("", "none")
        );
        assert_eq!(prefs.hidden, ["password"]);
        assert!(!prefs.order.is_empty());
        // Through the file and back.
        let text = toml::to_string(&prefs).unwrap();
        let back: TagPrefs = toml::from_str(&text).unwrap();
        assert_eq!(back.tag_set(), set);
        assert_eq!(
            back.tag_set().all().iter().position(|t| t.slug == "errand"),
            Some(25)
        );
        // Resetting stores nothing for the defaults.
        set.reset_all();
        prefs.observe(&set);
        assert!(prefs.overrides.is_empty() && prefs.hidden.is_empty() && prefs.order.is_empty());
        assert_eq!(prefs.custom.len(), 1);
    }

    #[test]
    fn damaged_tag_overrides_order_and_hidden_entries_are_dropped_one_by_one() {
        let text = r##"
            order = ["idea", "idea", "no-such-tag", "todo"]
            hidden = ["password", "errand", "nope", "PASSWORD"]
            [[custom]]
            slug = "errand"
            name = "Errand"
            [[overrides]]
            slug = "question"
            name = "  "
            icon = "no-such-icon"
            font_color = "red"
            highlight = "#00FF00"
            [[overrides]]
            slug = "important"
            name = "Idea"
            [[overrides]]
            slug = "not-a-default"
            name = "Whatever"
            [[overrides]]
            slug = "contact"
            name = "People"
        "##;
        let loaded: TagPrefs = toml::from_str(text).unwrap_or_default();
        let set = loaded.tag_set();
        // A bad field is ignored but the good one applies.
        assert_eq!(
            set.get("question").and_then(|t| t.highlight),
            Some(0x00FF00)
        );
        assert_eq!(
            set.get("question").map(|t| t.name.as_str()),
            Some("Question")
        );
        // A name another tag has is refused.
        assert_eq!(
            set.get("important").map(|t| t.name.as_str()),
            Some("Important")
        );
        assert!(set.get("not-a-default").is_none());
        assert_eq!(set.get("contact").map(|t| t.name.as_str()), Some("People"));
        // Only default tags can be hidden; the custom one stays.
        assert_eq!(set.hidden().len(), 1);
        assert!(set.all().iter().any(|t| t.slug == "errand"));
        // The order names idea then todo first; unknown and repeated entries are skipped, and
        // the rest follow in their usual order.
        let first: Vec<&str> = set.all().iter().take(3).map(|t| t.slug.as_str()).collect();
        assert_eq!(first, ["idea", "todo", "important"]);
        assert_eq!(set.all().len(), 29 - 1 + 1);
    }

    #[test]
    fn textured_pens_are_saved_and_an_unknown_texture_falls_back_to_a_plain_pen() {
        let mut prefs = DrawPrefs::default();
        let mut tools = default_pen_tools();
        tools.push(PenTool::textured(notecraft_engine::InkTexture::Galaxy, 3.0));
        tools.push(PenTool::textured(notecraft_engine::InkTexture::Pencil, 1.0));
        prefs.observe(&tools);
        let text = toml::to_string(&Prefs {
            draw: prefs,
            ..Prefs::default()
        })
        .unwrap();
        assert!(text.contains("galaxy") && text.contains("pencil"));
        let back: Prefs = toml::from_str(&text).unwrap();
        assert_eq!(back.draw.tools(), tools);
        // An older file has no texture key; a newer file may name one this version lacks.
        let text = r##"
            [draw]
            tools = [
                { kind = "pen", color = "#112233", width = 2.0 },
                { kind = "pen", color = "#445566", width = 2.0, texture = "sparkle" },
                { kind = "highlighter", color = "#FFF176", width = 8.0, texture = "gold" },
            ]
        "##;
        let tools = toml::from_str::<Prefs>(text).unwrap().draw.tools();
        assert_eq!(tools.len(), 3);
        for tool in &tools {
            assert_eq!(tool.style.texture, notecraft_engine::InkTexture::Plain);
        }
        assert_eq!(tools[1].style.color.to_hex(), "#445566");
    }

    #[test]
    fn damaged_pen_entries_are_dropped_or_put_in_range() {
        let text = r##"
            [draw]
            tools = [
                { kind = "pen", color = "#112233", width = 9999.0 },
                { kind = "chalk", color = "#112233", width = 1.0 },
                { kind = "pen", color = "red", width = 1.0 },
                { kind = "highlighter", color = "#FFF17680", width = -4.0 },
            ]
        "##;
        let prefs: Prefs = toml::from_str(text).unwrap();
        let tools = prefs.draw.tools();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].style.width_pt, 72.0);
        assert_eq!(tools[1].style.width_pt, 0.25);
        let many = format!(
            "[draw]
tools = [{}]",
            vec![r##"{ kind = "pen", color = "#000000", width = 1.0 }"##; 100].join(",")
        );
        let prefs: Prefs = toml::from_str(&many).unwrap();
        assert_eq!(prefs.draw.tools().len(), MAX_PEN_TOOLS);
    }

    #[test]
    fn ink_to_shape_is_remembered_and_a_bad_value_reads_as_off() {
        let mut prefs = DrawPrefs::default();
        assert!(!prefs.ink_to_shape);
        prefs.observe_ink_to_shape(true);
        let text = toml::to_string(&Prefs {
            draw: prefs,
            ..Prefs::default()
        })
        .unwrap();
        let back: Prefs = toml::from_str(&text).unwrap();
        assert!(back.draw.ink_to_shape);
        let odd: Prefs = toml::from_str("[draw]\nink_to_shape = \"yes\"\n").unwrap();
        assert!(!odd.draw.ink_to_shape);
        let none: Prefs = toml::from_str("[draw]\n").unwrap();
        assert!(!none.draw.ink_to_shape);
    }

    #[test]
    fn draw_with_touch_is_remembered_and_a_bad_value_reads_as_off() {
        let mut prefs = DrawPrefs::default();
        assert!(!prefs.draw_with_touch);
        prefs.observe_draw_with_touch(true);
        let text = toml::to_string(&Prefs {
            draw: prefs,
            ..Prefs::default()
        })
        .unwrap();
        let back: Prefs = toml::from_str(&text).unwrap();
        assert!(back.draw.draw_with_touch);
        let odd: Prefs = toml::from_str("[draw]\ndraw_with_touch = 3\n").unwrap();
        assert!(!odd.draw.draw_with_touch);
        let none: Prefs = toml::from_str("[draw]\n").unwrap();
        assert!(!none.draw.draw_with_touch);
    }

    #[test]
    fn damaged_sizes_fall_back_to_bounds() {
        let w = WindowPrefs {
            width: f32::NAN,
            height: 10.0,
            x: Some(f32::INFINITY),
            y: Some(5.0),
            maximized: false,
        };
        assert_eq!(w.size(), MIN_SIZE);
        assert_eq!(w.position(), None);
        let huge = WindowPrefs {
            width: 1e9,
            ..WindowPrefs::default()
        };
        assert_eq!(huge.size(), [MAX_COORD, 800.0]);
    }

    #[test]
    fn observes_normal_maximized_and_minimized_windows() {
        let mut w = WindowPrefs::default();
        let normal = egui::ViewportInfo {
            inner_rect: Some(egui::Rect::from_min_size(
                egui::pos2(10.0, 40.0),
                egui::vec2(1000.4, 700.6),
            )),
            outer_rect: Some(egui::Rect::from_min_size(
                egui::pos2(10.0, 10.0),
                egui::vec2(1000.0, 730.0),
            )),
            ..Default::default()
        };
        w.observe(&normal);
        assert_eq!(
            (w.width, w.height, w.x, w.y),
            (1000.0, 701.0, Some(10.0), Some(10.0))
        );

        let maximized = egui::ViewportInfo {
            maximized: Some(true),
            inner_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(2560.0, 1400.0),
            )),
            ..Default::default()
        };
        w.observe(&maximized);
        assert!(w.maximized);
        assert_eq!(w.width, 1000.0, "keeps the normal size while maximized");

        let minimized = egui::ViewportInfo {
            minimized: Some(true),
            ..Default::default()
        };
        w.observe(&minimized);
        assert!(w.maximized, "minimizing changes nothing");
    }

    #[test]
    fn missing_keys_use_defaults() {
        let p: Prefs = serde_json::from_str(r#"{"window":{"width":900.0}}"#).unwrap();
        assert_eq!(p.window.width, 900.0);
        assert_eq!(p.window.height, 800.0);
        let empty: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Prefs::default());
    }

    #[test]
    fn theme_defaults_and_bad_values() {
        let t = ThemePrefs::default();
        assert_eq!((t.preset.as_str(), t.mode.as_str()), ("m365", "system"));
        let p: Prefs =
            serde_json::from_str(r#"{"theme":{"preset":"neon","mode":"sepia"}}"#).unwrap();
        assert_eq!(p.theme.preset(), Preset::M365);
        assert_eq!(p.theme.mode(), Mode::System);
        let odd = ThemePrefs {
            preset: "onenote2019".into(),
            mode: "sepia".into(),
        };
        assert_eq!(
            (odd.preset(), odd.mode()),
            (Preset::OneNote2019, Mode::System)
        );
    }

    #[test]
    fn recents_round_trip_and_drop_bad_entries() {
        let p: Prefs = serde_json::from_str(
            r#"{"recent":{"items":[
                {"kind":"notebook","path":"/n/Work"},
                {"kind":"folder","path":"/n/Old"},
                {"kind":"page","path":""},
                {"kind":"page","path":"/n/a.md"},
                {"path":"/n/no-kind"}
            ]}}"#,
        )
        .unwrap();
        let recents = p.recent.recents();
        let paths: Vec<&str> = recents.items().iter().map(|i| i.path.as_str()).collect();
        assert_eq!(paths, ["/n/Work", "/n/a.md"]);

        let mut saved = RecentPrefs::default();
        saved.observe(&recents);
        assert_eq!(saved.recents(), recents);
        assert_eq!(
            saved.items.first().map(|e| e.kind.as_str()),
            Some("notebook")
        );
    }

    #[test]
    fn ribbon_reads_old_and_bad_values_and_round_trips() {
        let old: Prefs = serde_json::from_str(r#"{"ribbon":{"collapsed":true}}"#).unwrap();
        assert_eq!(old.ribbon.show(), RibbonShow::TabsOnly);
        assert_eq!(old.ribbon.layout(), RibbonLayout::Classic);
        let bad: Prefs =
            serde_json::from_str(r#"{"ribbon":{"layout":"compact","show":"hidden"}}"#).unwrap();
        assert_eq!(
            (bad.ribbon.layout(), bad.ribbon.show()),
            (RibbonLayout::Classic, RibbonShow::Always)
        );
        let mut r = RibbonPrefs::default();
        r.observe(RibbonLayout::Simplified, RibbonShow::FullScreen);
        assert_eq!(
            (r.layout(), r.show(), r.collapsed),
            (RibbonLayout::Simplified, RibbonShow::FullScreen, false)
        );
        r.observe(RibbonLayout::Simplified, RibbonShow::TabsOnly);
        assert!(r.collapsed, "an older build opens it collapsed");
    }

    #[test]
    fn recent_colors_round_trip() {
        let p: Prefs = serde_json::from_str(r##"{"colors":{"recent":["#112233"]}}"##).unwrap();
        assert_eq!(p.colors.recent, ["#112233"]);
        let mut c = ColorPrefs::default();
        c.observe(&["#AABBCC".to_owned()]);
        assert_eq!(c.recent, ["#AABBCC"]);
        let empty: Prefs = serde_json::from_str("{}").unwrap();
        assert!(empty.colors.recent.is_empty());
    }

    #[test]
    fn theme_round_trips() {
        let mut t = ThemePrefs::default();
        t.observe(Preset::OneNote2016, Mode::Dark);
        assert_eq!((t.preset(), t.mode()), (Preset::OneNote2016, Mode::Dark));
        assert_eq!(t.preset, "onenote2016");
        assert_eq!(t.mode, "dark");
    }
}

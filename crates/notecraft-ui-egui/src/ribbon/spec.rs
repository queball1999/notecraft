//! The ribbon as data: tabs, groups, and buttons, each bound to a command id. The ribbon
//! widget only renders this table. Tab and group names and order follow OneNote 2016 to 2021;
//! there are no tabs OneNote does not have (build_plan/02 PR 0.5).

use crate::i18n::tr;
use notecraft_engine::cmd::{ids, CommandId, Map, Value};

use crate::icons::Icon;

/// A fixed argument value for a button or menu item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArgValue {
    Str(&'static str),
    Int(i64),
    Num(f64),
}

/// One named argument passed when a button or menu item runs its command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arg {
    pub name: &'static str,
    pub value: ArgValue,
}

pub const fn str_arg(name: &'static str, value: &'static str) -> Arg {
    Arg {
        name,
        value: ArgValue::Str(value),
    }
}

pub const fn int_arg(name: &'static str, value: i64) -> Arg {
    Arg {
        name,
        value: ArgValue::Int(value),
    }
}

pub const fn num_arg(name: &'static str, value: f64) -> Arg {
    Arg {
        name,
        value: ArgValue::Num(value),
    }
}

/// The JSON arguments for a command: an object, or null when there are none.
pub fn args_value(args: &[Arg]) -> Value {
    if args.is_empty() {
        return Value::Null;
    }
    let mut map = Map::new();
    for arg in args {
        let value = match arg.value {
            ArgValue::Str(s) => Value::from(s),
            ArgValue::Int(i) => Value::from(i),
            ArgValue::Num(n) => Value::from(n),
        };
        map.insert(arg.name.to_owned(), value);
    }
    Value::Object(map)
}

/// An entry in a dropdown menu or the File backstage list.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// A message id in the string table (or, for a literal item, the text itself).
    pub label: &'static str,
    /// The label is not translated (a font name, a theme name, a number).
    pub literal: bool,
    pub command: CommandId,
    pub args: &'static [Arg],
    pub preview: Preview,
}

/// What a menu item shows in front of its label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preview {
    None,
    /// A color swatch, 0xRRGGBB.
    Color(u32),
    /// A stroke of this width in points.
    Width(f32),
}

impl Item {
    pub const fn new(label: &'static str, command: CommandId) -> Self {
        Self {
            label,
            literal: false,
            command,
            args: &[],
            preview: Preview::None,
        }
    }

    /// An item whose label is shown as written: a font, theme, or paper name, or a number.
    pub const fn literal(label: &'static str, command: CommandId) -> Self {
        Self {
            literal: true,
            ..Self::new(label, command)
        }
    }

    /// The label to show, in the current locale.
    pub fn text(&self) -> String {
        if self.literal {
            self.label.to_owned()
        } else {
            tr(self.label)
        }
    }

    pub const fn args(mut self, args: &'static [Arg]) -> Self {
        self.args = args;
        self
    }

    pub const fn color(mut self, rgb: u32) -> Self {
        self.preview = Preview::Color(rgb);
        self
    }

    pub const fn width(mut self, points: f32) -> Self {
        self.preview = Preview::Width(points);
        self
    }
}

/// How a color menu lays out its swatches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    /// Office's layout: Theme Colors (the first row of hues apart from their tints and
    /// shades) and a row of Standard Colors.
    Theme,
    /// One plain grid.
    Grid,
}

/// A color picker menu: swatches, Recent Colors, an optional "no color" entry, and an
/// optional More Colors dialog. The chosen color goes to the button's command as `arg` =
/// `#RRGGBB`.
#[derive(Clone, Copy, Debug)]
pub struct ColorMenu {
    /// The button applies the last color used (shown as the bar under its icon) and its
    /// arrow opens the picker; otherwise the whole button opens the picker.
    pub split: bool,
    pub arg: &'static str,
    pub colors: &'static [u32],
    pub columns: usize,
    pub palette: Palette,
    /// The bar's color before anything is picked.
    pub default: u32,
    /// Label and argument value of the "no color" entry, if the command has one.
    pub none: Option<(&'static str, &'static str)>,
    /// The "no color" entry comes last instead of first (Text Highlight Color).
    pub none_last: bool,
    /// Offer More Colors, which opens the Colors dialog.
    pub custom: bool,
}

/// An editable box with a list, as OneNote's Font and Font Size boxes. What is typed or
/// picked goes to the button's command as `arg`.
#[derive(Clone, Copy, Debug)]
pub struct Combo {
    /// The list when nothing better is known; the font box lists the installed families.
    pub items: &'static [Item],
    /// The value shown until the selection says otherwise.
    pub current: &'static str,
    pub width: f32,
    pub arg: &'static str,
    /// Typing filters the list (the font box).
    pub search: bool,
    /// The value is a number from `min` to `max` (the size box); other text is ignored.
    pub number: Option<(f64, f64)>,
    /// Use the installed font families as the list once they are known.
    pub fonts: bool,
}

/// How a button is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 32 px icon with the label under it.
    Large,
    /// 16 px icon with the label beside it.
    Small,
    /// 16 px icon only; the label is the tooltip and the accessible name.
    IconOnly,
}

/// What a button's menu does.
#[derive(Clone, Copy, Debug)]
pub enum Menu {
    None,
    /// The button runs its command; its arrow opens the menu.
    Split(&'static [Item]),
    /// The whole button opens the menu.
    Dropdown(&'static [Item]),
    /// A color picker.
    Colors(ColorMenu),
    /// A grid to pick a table size; runs the button's command with `rows` and `columns`.
    TableGrid,
    /// The button is drawn as an editable box with a list.
    Combo(Combo),
    /// The whole button opens a gallery of paper thumbnails, one card per item (Rule Lines).
    /// Each item's `style` argument names the rule lines style its card draws.
    Papers(&'static [Item]),
    /// The whole button opens the Shapes gallery: one cell per preset, then the Shape Fill,
    /// Shape Outline, and Shape Weight submenus.
    Shapes(&'static ShapesMenu),
    /// Format Background: the Rule Lines and Grid Lines cards, then submenus for the rule line
    /// color and the page color.
    Background(&'static BackgroundMenu),
}

/// What the Shapes dropdown holds.
#[derive(Clone, Copy, Debug)]
pub struct ShapesMenu {
    /// One cell per preset; each item's `kind` argument names the preset its cell draws.
    pub kinds: &'static [Item],
    /// The Shape Fill submenu (`shape.set_style { fill }`).
    pub fill: ColorMenu,
    /// The Shape Outline submenu (`shape.set_style { stroke }`).
    pub outline: ColorMenu,
    /// The Shape Weight submenu (`shape.set_style { width }`).
    pub weights: &'static [Item],
}

/// What the Format Background dropdown holds.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundMenu {
    /// The cards, as the Rule Lines menu's items.
    pub papers: &'static [Item],
    /// The Rule Line Color submenu (`view.rule_line_color`).
    pub rule_color: ColorMenu,
    /// The Page Color submenu (`view.page_color`).
    pub page_color: ColorMenu,
}

impl Menu {
    /// The fixed menu items; color pickers and the table grid build theirs at run time.
    pub fn items(&self) -> &'static [Item] {
        match self {
            Self::Split(items) | Self::Dropdown(items) | Self::Papers(items) => items,
            Self::Background(menu) => menu.papers,
            Self::Shapes(menu) => menu.kinds,
            Self::Combo(combo) => combo.items,
            Self::None | Self::Colors(_) | Self::TableGrid => &[],
        }
    }

    /// Whether clicking the button's main part runs its command (rather than opening the
    /// menu).
    pub fn is_split(&self) -> bool {
        match self {
            Self::Split(_) => true,
            Self::Colors(colors) => colors.split,
            Self::None
            | Self::Dropdown(_)
            | Self::Papers(_)
            | Self::Shapes(_)
            | Self::Background(_)
            | Self::TableGrid
            | Self::Combo(_) => false,
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Button {
    /// The message id of the label (also its stable identity).
    pub label: &'static str,
    pub icon: Icon,
    /// The command the button runs, or for a dropdown the command its items share.
    pub command: CommandId,
    pub args: &'static [Arg],
    pub size: Size,
    pub menu: Menu,
}

impl Button {
    /// The label to show, in the current locale.
    pub fn text(&self) -> String {
        tr(self.label)
    }

    pub const fn large(label: &'static str, icon: Icon, command: CommandId) -> Self {
        Self::new(label, icon, command, Size::Large)
    }

    pub const fn small(label: &'static str, icon: Icon, command: CommandId) -> Self {
        Self::new(label, icon, command, Size::Small)
    }

    pub const fn icon(label: &'static str, icon: Icon, command: CommandId) -> Self {
        Self::new(label, icon, command, Size::IconOnly)
    }

    const fn new(label: &'static str, icon: Icon, command: CommandId, size: Size) -> Self {
        Self {
            label,
            icon,
            command,
            args: &[],
            size,
            menu: Menu::None,
        }
    }

    pub const fn args(mut self, args: &'static [Arg]) -> Self {
        self.args = args;
        self
    }

    pub const fn split(mut self, items: &'static [Item]) -> Self {
        self.menu = Menu::Split(items);
        self
    }

    pub const fn dropdown(mut self, items: &'static [Item]) -> Self {
        self.menu = Menu::Dropdown(items);
        self
    }

    pub const fn papers(mut self, items: &'static [Item]) -> Self {
        self.menu = Menu::Papers(items);
        self
    }

    pub const fn shapes(mut self, menu: &'static ShapesMenu) -> Self {
        self.menu = Menu::Shapes(menu);
        self
    }

    pub const fn background(mut self, menu: &'static BackgroundMenu) -> Self {
        self.menu = Menu::Background(menu);
        self
    }

    pub const fn colors(mut self, menu: ColorMenu) -> Self {
        self.menu = Menu::Colors(menu);
        self
    }

    pub const fn table_grid(mut self) -> Self {
        self.menu = Menu::TableGrid;
        self
    }

    pub const fn combo(mut self, combo: Combo) -> Self {
        self.menu = Menu::Combo(combo);
        self
    }
}

/// The main color grid: ten hues in five rows (the hue, three lighter tints, and a darker
/// shade). Original values.
pub const COLOR_GRID: &[u32] = &[
    0x1F1F1F, 0x6B6B6B, 0xC62828, 0xE65100, 0xF9A825, 0x2E7D32, 0x00838F, 0x1565C0, 0x4527A0,
    0xAD1457, 0xD2D2D2, 0xE1E1E1, 0xF4D4D4, 0xFADCCC, 0xFEEED3, 0xD5E5D6, 0xCCE6E9, 0xD0E0F2,
    0xDAD4EC, 0xEFD0DD, 0xA5A5A5, 0xC4C4C4, 0xE8A9A9, 0xF5B999, 0xFDDCA8, 0xABCBAD, 0x99CDD2,
    0xA1C1E6, 0xB5A9D9, 0xDEA1BC, 0x6D6D6D, 0x9F9F9F, 0xDA7373, 0xEF8E59, 0xFBC671, 0x77AA7A,
    0x59AEB6, 0x679BD6, 0x8673C1, 0xCA6692, 0x141414, 0x464646, 0x811A1A, 0x963500, 0xA26D18,
    0x1E5120, 0x00555D, 0x0E427D, 0x2D1968, 0x700D39,
];

/// The Standard Colors row under Theme Colors: ten plain hues. Original values.
pub const STANDARD_COLORS: &[u32] = &[
    0xB71C1C, 0xE53935, 0xFB8C00, 0xFDD835, 0x9CCC65, 0x43A047, 0x29B6F6, 0x1E88E5, 0x1A237E,
    0x7B1FA2,
];

/// Highlighter colors, fifteen as in OneNote: the light ones read text through, the dark ones
/// suit light text. Original values.
pub const HIGHLIGHT_GRID: &[u32] = &[
    0xFFF176, 0xA5D6A7, 0x80DEEA, 0xF48FB1, 0x90CAF9, 0xFFCC80, 0xCE93D8, 0xC5E1A5, 0xBCAAA4,
    0xE0E0E0, 0xEF5350, 0x26A69A, 0x5C6BC0, 0x9E9E9E, 0x616161,
];

/// Page background colors: soft enough for any ink color on top.
pub const PAGE_COLOR_GRID: &[u32] = &[
    0xDCEBF7, 0xE2F0D9, 0xFFF8DC, 0xFBE3EC, 0xECE3F5, 0xFDE9D9, 0xE0F7FA, 0xF1F8E9, 0xFFF3E0,
    0xEEEEEE,
];

/// How a gallery draws its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GalleryKind {
    /// Each entry is drawn in its own style (size and weight), as the Styles gallery.
    Styles,
    /// Each entry has its tag icon and, for the first nine, its Ctrl+number shortcut.
    Tags,
}

/// An in-ribbon gallery, as OneNote's Styles and Tags: a bordered box showing `visible`
/// entries, arrows to scroll through them, and a More arrow that opens the full list.
///
/// The gallery is backed by a dropdown button (`button`) whose items are the full list. That
/// button is what the simplified ribbon, the More Options menu, key tips, and the command
/// tests see, so a gallery is one dropdown there. In the classic ribbon the first
/// `scroll_len` items are the entries the box scrolls through; the rest of the list (such as
/// Customize Tags) is only in the More menu.
#[derive(Clone, Copy, Debug)]
pub struct Gallery {
    pub button: Button,
    pub kind: GalleryKind,
    /// How many entries show at once, and how far an arrow scrolls.
    pub visible: usize,
    /// Width of the entry box in points.
    pub width: f32,
    /// How many leading items of the list are entries of the box.
    pub scroll_len: usize,
}

impl Gallery {
    pub const fn new(
        kind: GalleryKind,
        button: Button,
        visible: usize,
        width: f32,
        scroll_len: usize,
    ) -> Self {
        Self {
            button,
            kind,
            visible,
            width,
            scroll_len,
        }
    }

    /// The full list, which the More arrow opens.
    pub fn items(&self) -> &'static [Item] {
        self.button.menu.items()
    }

    /// The items the box scrolls through.
    pub fn entries(&self) -> &'static [Item] {
        let items = self.items();
        items.get(..self.scroll_len).unwrap_or(items)
    }
}

/// One column of a group.
#[derive(Clone, Copy, Debug)]
pub enum Column {
    /// A gallery of entries.
    Gallery(Gallery),
    /// One large button.
    Large(Button),
    /// Up to three small buttons stacked.
    Stack(&'static [Button]),
    /// Up to three rows of small or icon-only buttons.
    Rows(&'static [&'static [Button]]),
    /// The Draw tab's pens and highlighters: one tall button per tool of the list the user
    /// keeps (see `ribbon::tools`). The list is data, so these are not in [`Group::buttons`].
    Tools,
}

#[derive(Clone, Copy, Debug)]
pub struct Group {
    /// The message id of the group's name.
    pub name: &'static str,
    pub columns: &'static [Column],
}

#[derive(Clone, Copy, Debug)]
pub enum TabKind {
    /// The File tab: a full-window list of entries instead of groups.
    Backstage(&'static [Item]),
    Groups(&'static [Group]),
}

#[derive(Clone, Copy, Debug)]
pub struct Tab {
    /// The message id of the tab's name.
    pub name: &'static str,
    /// The key tip letter (Alt, then this letter).
    pub key: &'static str,
    pub kind: TabKind,
}

impl Tab {
    /// The tab's name, in the current locale.
    pub fn title(&self) -> String {
        tr(self.name)
    }
}

impl Group {
    /// The group's name, in the current locale.
    pub fn title(&self) -> String {
        tr(self.name)
    }

    /// Every button in the group, in drawing order.
    pub fn buttons(&self) -> impl Iterator<Item = &'static Button> + '_ {
        self.columns
            .iter()
            .flat_map(|column| -> Vec<&'static Button> {
                match column {
                    Column::Gallery(gallery) => vec![&gallery.button],
                    Column::Large(button) => vec![button],
                    Column::Stack(buttons) => buttons.iter().collect(),
                    Column::Rows(rows) => rows.iter().flat_map(|row| row.iter()).collect(),
                    Column::Tools => Vec::new(),
                }
            })
    }
}

/// Every command the ribbon can run, with the label it shows: buttons, their menu items,
/// and the File backstage entries.
pub fn all_commands() -> Vec<(String, CommandId, &'static [Arg])> {
    let mut out = Vec::new();
    for tab in TABS.iter().chain(CONTEXT_TABS) {
        match tab.kind {
            TabKind::Backstage(items) => {
                out.extend(items.iter().map(|i| (i.text(), i.command, i.args)));
            }
            TabKind::Groups(groups) => {
                for button in groups.iter().flat_map(|g| g.buttons().collect::<Vec<_>>()) {
                    out.push((button.text(), button.command, button.args));
                    let items = button.menu.items();
                    out.extend(items.iter().map(|i| (i.text(), i.command, i.args)));
                }
            }
        }
    }
    out
}

// File tab

const BACKSTAGE: &[Item] = &[
    Item::new("ribbon-file-info", ids::FILE_INFO),
    Item::new("ribbon-file-new", ids::FILE_NEW_NOTEBOOK),
    Item::new("ribbon-file-open", ids::FILE_OPEN),
    Item::new("ribbon-file-save-as", ids::FILE_SAVE_AS),
    Item::new("ribbon-file-print", ids::FILE_PRINT),
    Item::new("ribbon-file-export", ids::FILE_EXPORT),
    Item::new("ribbon-file-close", ids::FILE_CLOSE_NOTEBOOK),
    Item::new("ribbon-file-options", ids::FILE_OPTIONS),
    Item::new("ribbon-file-about", ids::FILE_ABOUT),
];

// Home tab

const PASTE_OPTIONS: &[Item] = &[
    Item::new(
        "ribbon-home-keep-source-formatting",
        ids::EDIT_PASTE_KEEP_FORMATTING,
    ),
    Item::new(
        "ribbon-home-merge-formatting",
        ids::EDIT_PASTE_MERGE_FORMATTING,
    ),
    Item::new("ribbon-home-keep-text-only", ids::EDIT_PASTE_TEXT_ONLY),
    Item::new("ribbon-home-paste-as-picture", ids::EDIT_PASTE_PICTURE),
];

const CLIPBOARD: Group = Group {
    name: "ribbon-home-group-clipboard",
    columns: &[
        Column::Large(
            Button::large("ribbon-home-paste", Icon::Paste, ids::EDIT_PASTE).split(PASTE_OPTIONS),
        ),
        Column::Stack(&[
            Button::small("ribbon-home-cut", Icon::Cut, ids::EDIT_CUT),
            Button::small("ribbon-home-copy", Icon::Copy, ids::EDIT_COPY),
            Button::small(
                "ribbon-home-format-painter",
                Icon::FormatPainter,
                ids::EDIT_FORMAT_PAINTER,
            ),
        ]),
    ],
};

/// Font families offered in the Font list. Only the names are stored; nothing is bundled.
const FONTS: &[Item] = &[
    Item::literal("Calibri", ids::FORMAT_FONT_FAMILY).args(&[str_arg("name", "Calibri")]),
    Item::literal("Arial", ids::FORMAT_FONT_FAMILY).args(&[str_arg("name", "Arial")]),
    Item::literal("Segoe UI", ids::FORMAT_FONT_FAMILY).args(&[str_arg("name", "Segoe UI")]),
    Item::literal("Georgia", ids::FORMAT_FONT_FAMILY).args(&[str_arg("name", "Georgia")]),
    Item::literal("Times New Roman", ids::FORMAT_FONT_FAMILY)
        .args(&[str_arg("name", "Times New Roman")]),
    Item::literal("Consolas", ids::FORMAT_FONT_FAMILY).args(&[str_arg("name", "Consolas")]),
];

const FONT_SIZES: &[Item] = &[
    Item::literal("8", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 8.0)]),
    Item::literal("9", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 9.0)]),
    Item::literal("10", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 10.0)]),
    Item::literal("11", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 11.0)]),
    Item::literal("12", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 12.0)]),
    Item::literal("14", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 14.0)]),
    Item::literal("16", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 16.0)]),
    Item::literal("18", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 18.0)]),
    Item::literal("20", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 20.0)]),
    Item::literal("24", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 24.0)]),
    Item::literal("28", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 28.0)]),
    Item::literal("36", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 36.0)]),
    Item::literal("48", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 48.0)]),
    Item::literal("72", ids::FORMAT_FONT_SIZE).args(&[num_arg("points", 72.0)]),
];

const BASIC_TEXT: Group = Group {
    name: "ribbon-home-group-basic-text",
    columns: &[Column::Rows(&[
        &[
            Button::small("ribbon-home-font", Icon::Font, ids::FORMAT_FONT_FAMILY).combo(Combo {
                items: FONTS,
                current: "Calibri",
                width: 128.0,
                arg: "name",
                search: true,
                number: None,
                fonts: true,
            }),
            Button::small(
                "ribbon-home-font-size",
                Icon::FontSize,
                ids::FORMAT_FONT_SIZE,
            )
            .combo(Combo {
                items: FONT_SIZES,
                current: "11",
                width: 44.0,
                arg: "points",
                search: false,
                number: Some((1.0, 1638.0)),
                fonts: false,
            }),
            Button::icon("ribbon-home-bullets", Icon::Bullets, ids::FORMAT_BULLETS),
            Button::icon(
                "ribbon-home-numbering",
                Icon::Numbering,
                ids::FORMAT_NUMBERING,
            ),
            Button::icon(
                "ribbon-home-decrease-indent",
                Icon::Outdent,
                ids::FORMAT_OUTDENT,
            ),
            Button::icon(
                "ribbon-home-increase-indent",
                Icon::Indent,
                ids::FORMAT_INDENT,
            ),
            Button::icon(
                "ribbon-home-clear-all-formatting",
                Icon::ClearFormatting,
                ids::FORMAT_CLEAR,
            ),
        ],
        &[
            Button::icon("ribbon-home-bold", Icon::Bold, ids::FORMAT_BOLD),
            Button::icon("ribbon-home-italic", Icon::Italic, ids::FORMAT_ITALIC),
            Button::icon(
                "ribbon-home-underline",
                Icon::Underline,
                ids::FORMAT_UNDERLINE,
            ),
            Button::icon(
                "ribbon-home-strikethrough",
                Icon::Strikethrough,
                ids::FORMAT_STRIKETHROUGH,
            ),
            Button::icon(
                "ribbon-home-subscript",
                Icon::Subscript,
                ids::FORMAT_SUBSCRIPT,
            ),
            Button::icon(
                "ribbon-home-superscript",
                Icon::Superscript,
                ids::FORMAT_SUPERSCRIPT,
            ),
            Button::icon(
                "ribbon-home-text-highlight-color",
                Icon::Highlight,
                ids::FORMAT_HIGHLIGHT,
            )
            .colors(ColorMenu {
                split: true,
                arg: "color",
                colors: HIGHLIGHT_GRID,
                columns: 5,
                palette: Palette::Grid,
                default: 0xFFF176,
                none: Some(("ribbon-home-no-color", "none")),
                none_last: true,
                custom: true,
            }),
            Button::icon(
                "ribbon-home-font-color",
                Icon::FontColor,
                ids::FORMAT_FONT_COLOR,
            )
            .colors(ColorMenu {
                split: true,
                arg: "color",
                colors: COLOR_GRID,
                columns: 10,
                palette: Palette::Theme,
                default: 0xE53935,
                none: Some(("ribbon-home-automatic", "none")),
                none_last: false,
                custom: true,
            }),
        ],
        &[
            Button::icon(
                "ribbon-home-align-left",
                Icon::AlignLeft,
                ids::FORMAT_ALIGN_LEFT,
            ),
            Button::icon(
                "ribbon-home-center",
                Icon::AlignCenter,
                ids::FORMAT_ALIGN_CENTER,
            ),
            Button::icon(
                "ribbon-home-align-right",
                Icon::AlignRight,
                ids::FORMAT_ALIGN_RIGHT,
            ),
        ],
    ])],
};

const ALL_STYLES: &[Item] = &[
    Item::new("ribbon-home-heading-1", ids::STYLE_APPLY).args(&[str_arg("style", "heading1")]),
    Item::new("ribbon-home-heading-2", ids::STYLE_APPLY).args(&[str_arg("style", "heading2")]),
    Item::new("ribbon-home-heading-3", ids::STYLE_APPLY).args(&[str_arg("style", "heading3")]),
    Item::new("ribbon-home-heading-4", ids::STYLE_APPLY).args(&[str_arg("style", "heading4")]),
    Item::new("ribbon-home-heading-5", ids::STYLE_APPLY).args(&[str_arg("style", "heading5")]),
    Item::new("ribbon-home-heading-6", ids::STYLE_APPLY).args(&[str_arg("style", "heading6")]),
    Item::new("ribbon-home-page-title", ids::STYLE_APPLY).args(&[str_arg("style", "title")]),
    Item::new("ribbon-home-citation", ids::STYLE_APPLY).args(&[str_arg("style", "citation")]),
    Item::new("ribbon-home-quote", ids::STYLE_APPLY).args(&[str_arg("style", "quote")]),
    Item::new("ribbon-home-code", ids::STYLE_APPLY).args(&[str_arg("style", "code")]),
    Item::new("ribbon-home-normal", ids::STYLE_APPLY).args(&[str_arg("style", "normal")]),
];

const STYLES: Group = Group {
    name: "ribbon-home-group-styles",
    columns: &[Column::Gallery(Gallery::new(
        GalleryKind::Styles,
        Button::large("ribbon-home-styles", Icon::Style, ids::STYLE_APPLY).dropdown(ALL_STYLES),
        2,
        132.0,
        11,
    ))],
};

/// The Tags list. The tag entries here are only placeholders (the first three default tags):
/// the gallery and every menu that shows this list build the real entries from the session's
/// tags each frame (default and custom, renamed, hidden, and moved), then add Customize Tags
/// and Remove Tag from below.
const MORE_TAGS: &[Item] = &[
    Item::new("ribbon-home-to-do", ids::TAG_APPLY).args(&[str_arg("tag", "todo")]),
    Item::new("ribbon-home-important", ids::TAG_APPLY).args(&[str_arg("tag", "important")]),
    Item::new("ribbon-home-question", ids::TAG_APPLY).args(&[str_arg("tag", "question")]),
    Item::new("ribbon-home-customize-tags", ids::TAG_CUSTOMIZE),
    Item::new("ribbon-home-remove-tag", ids::TAG_REMOVE),
];

const TAGS: Group = Group {
    name: "ribbon-home-group-tags",
    columns: &[
        Column::Gallery(Gallery::new(
            GalleryKind::Tags,
            Button::large("ribbon-home-tags", Icon::Tag, ids::TAG_APPLY).dropdown(MORE_TAGS),
            2,
            160.0,
            3,
        )),
        Column::Large(Button::large(
            "ribbon-home-to-do-tag",
            Icon::TodoTag,
            ids::TAG_TODO,
        )),
        Column::Large(Button::large(
            "ribbon-home-find-tags",
            Icon::FindTags,
            ids::TAG_FIND,
        )),
    ],
};

const EMAIL: Group = Group {
    name: "ribbon-home-group-email",
    columns: &[Column::Large(Button::large(
        "ribbon-home-email-page",
        Icon::Email,
        ids::EMAIL_PAGE,
    ))],
};

const MEETINGS: Group = Group {
    name: "ribbon-home-group-meetings",
    columns: &[Column::Large(Button::large(
        "ribbon-home-meeting-details",
        Icon::Meeting,
        ids::MEETING_DETAILS,
    ))],
};

// Insert tab

/// Page templates. These are NoteCraft's own templates, named by purpose.
const TEMPLATES: &[Item] = &[
    Item::new("ribbon-insert-blank", ids::INSERT_PAGE_TEMPLATE)
        .args(&[str_arg("template", "blank")]),
    Item::new("ribbon-insert-meeting-notes", ids::INSERT_PAGE_TEMPLATE)
        .args(&[str_arg("template", "meeting")]),
    Item::new("ribbon-insert-to-do-list", ids::INSERT_PAGE_TEMPLATE)
        .args(&[str_arg("template", "todo")]),
    Item::new(
        "ribbon-insert-simple-lecture-notes",
        ids::INSERT_PAGE_TEMPLATE,
    )
    .args(&[str_arg("template", "lecture")]),
    Item::new("ribbon-insert-project-overview", ids::INSERT_PAGE_TEMPLATE)
        .args(&[str_arg("template", "project")]),
];

/// Common symbols. The values are escapes so the source stays ASCII.
const SYMBOLS: &[Item] = &[
    Item::new("ribbon-insert-degree", ids::INSERT_SYMBOL).args(&[str_arg("symbol", "\u{00B0}")]),
    Item::new("ribbon-insert-plus-minus", ids::INSERT_SYMBOL)
        .args(&[str_arg("symbol", "\u{00B1}")]),
    Item::new("ribbon-insert-multiplication", ids::INSERT_SYMBOL)
        .args(&[str_arg("symbol", "\u{00D7}")]),
    Item::new("ribbon-insert-division", ids::INSERT_SYMBOL).args(&[str_arg("symbol", "\u{00F7}")]),
    Item::new("ribbon-insert-pi", ids::INSERT_SYMBOL).args(&[str_arg("symbol", "\u{03C0}")]),
    Item::new("ribbon-insert-euro", ids::INSERT_SYMBOL).args(&[str_arg("symbol", "\u{20AC}")]),
    Item::new("ribbon-insert-copyright", ids::INSERT_SYMBOL).args(&[str_arg("symbol", "\u{00A9}")]),
    Item::new("ribbon-insert-check-mark", ids::INSERT_SYMBOL)
        .args(&[str_arg("symbol", "\u{2713}")]),
];

const INSERT_GROUPS: &[Group] = &[
    Group {
        name: "ribbon-insert-group-insert",
        columns: &[Column::Large(Button::large(
            "ribbon-insert-insert-space",
            Icon::InsertSpace,
            ids::INSERT_SPACE,
        ))],
    },
    Group {
        name: "ribbon-insert-group-tables",
        columns: &[Column::Large(
            Button::large("ribbon-insert-table", Icon::Table, ids::INSERT_TABLE).table_grid(),
        )],
    },
    Group {
        name: "ribbon-insert-group-files",
        columns: &[
            Column::Large(Button::large(
                "ribbon-insert-file-printout",
                Icon::FilePrintout,
                ids::INSERT_FILE_PRINTOUT,
            )),
            Column::Large(Button::large(
                "ribbon-insert-file-attachment",
                Icon::FileAttachment,
                ids::INSERT_FILE_ATTACHMENT,
            )),
        ],
    },
    Group {
        name: "ribbon-insert-group-images",
        columns: &[
            // OneNote's order: Screen Clipping, then Pictures.
            Column::Large(Button::large(
                "ribbon-insert-screen-clipping",
                Icon::ScreenClipping,
                ids::INSERT_SCREEN_CLIPPING,
            )),
            Column::Large(Button::large(
                "ribbon-insert-pictures",
                Icon::Picture,
                ids::INSERT_PICTURE,
            )),
        ],
    },
    Group {
        name: "ribbon-insert-group-links",
        columns: &[Column::Large(Button::large(
            "ribbon-insert-link",
            Icon::Link,
            ids::INSERT_LINK,
        ))],
    },
    Group {
        name: "ribbon-insert-group-recording",
        columns: &[
            Column::Large(Button::large(
                "ribbon-insert-record-audio",
                Icon::Audio,
                ids::INSERT_AUDIO,
            )),
            Column::Large(Button::large(
                "ribbon-insert-record-video",
                Icon::Video,
                ids::INSERT_VIDEO,
            )),
        ],
    },
    Group {
        name: "ribbon-insert-group-time-stamp",
        // Three large buttons, as in OneNote.
        columns: &[
            Column::Large(Button::large(
                "ribbon-insert-date",
                Icon::Date,
                ids::INSERT_DATE,
            )),
            Column::Large(Button::large(
                "ribbon-insert-time",
                Icon::Time,
                ids::INSERT_TIME,
            )),
            Column::Large(Button::large(
                "ribbon-insert-date-and-time",
                Icon::DateTime,
                ids::INSERT_DATE_TIME,
            )),
        ],
    },
    Group {
        name: "ribbon-insert-group-pages",
        columns: &[Column::Large(
            Button::large(
                "ribbon-insert-page-templates",
                Icon::PageTemplate,
                ids::INSERT_PAGE_TEMPLATE,
            )
            .split(TEMPLATES),
        )],
    },
    Group {
        name: "ribbon-insert-group-symbols",
        columns: &[
            Column::Large(Button::large(
                "ribbon-insert-equation",
                Icon::Equation,
                ids::INSERT_EQUATION,
            )),
            Column::Large(
                Button::large("ribbon-insert-symbol", Icon::Symbol, ids::INSERT_SYMBOL)
                    .split(SYMBOLS),
            ),
        ],
    },
];

// Draw tab

const ERASERS: &[Item] = &[
    Item::new("ribbon-draw-stroke-eraser", ids::DRAW_ERASER).args(&[str_arg("mode", "stroke")]),
    Item::new("ribbon-draw-small-eraser", ids::DRAW_ERASER)
        .args(&[str_arg("mode", "point"), str_arg("size", "small")]),
    Item::new("ribbon-draw-medium-eraser", ids::DRAW_ERASER)
        .args(&[str_arg("mode", "point"), str_arg("size", "medium")]),
    Item::new("ribbon-draw-large-eraser", ids::DRAW_ERASER)
        .args(&[str_arg("mode", "point"), str_arg("size", "large")]),
];

/// The Shapes gallery: the 16 presets, in `ShapeKind::ALL` order.
const SHAPE_KINDS: &[Item] = &[
    Item::new("ribbon-draw-line", ids::DRAW_SHAPE).args(&[str_arg("kind", "line")]),
    Item::new("ribbon-draw-arrow", ids::DRAW_SHAPE).args(&[str_arg("kind", "arrow")]),
    Item::new("ribbon-draw-double-arrow", ids::DRAW_SHAPE).args(&[str_arg("kind", "double_arrow")]),
    Item::new("ribbon-draw-rectangle", ids::DRAW_SHAPE).args(&[str_arg("kind", "rectangle")]),
    Item::new("ribbon-draw-rounded-rectangle", ids::DRAW_SHAPE)
        .args(&[str_arg("kind", "rounded_rectangle")]),
    Item::new("ribbon-draw-ellipse", ids::DRAW_SHAPE).args(&[str_arg("kind", "ellipse")]),
    Item::new("ribbon-draw-triangle", ids::DRAW_SHAPE).args(&[str_arg("kind", "triangle")]),
    Item::new("ribbon-draw-right-triangle", ids::DRAW_SHAPE)
        .args(&[str_arg("kind", "right_triangle")]),
    Item::new("ribbon-draw-diamond", ids::DRAW_SHAPE).args(&[str_arg("kind", "diamond")]),
    Item::new("ribbon-draw-pentagon", ids::DRAW_SHAPE).args(&[str_arg("kind", "pentagon")]),
    Item::new("ribbon-draw-hexagon", ids::DRAW_SHAPE).args(&[str_arg("kind", "hexagon")]),
    Item::new("ribbon-draw-parallelogram", ids::DRAW_SHAPE)
        .args(&[str_arg("kind", "parallelogram")]),
    Item::new("ribbon-draw-trapezoid", ids::DRAW_SHAPE).args(&[str_arg("kind", "trapezoid")]),
    Item::new("ribbon-draw-star", ids::DRAW_SHAPE).args(&[str_arg("kind", "star")]),
    Item::new("ribbon-draw-cloud", ids::DRAW_SHAPE).args(&[str_arg("kind", "cloud")]),
    Item::new("ribbon-draw-axes", ids::DRAW_SHAPE).args(&[str_arg("kind", "axes")]),
];

/// Outline widths the Shape Weight menu offers, in points.
const SHAPE_WEIGHTS: &[Item] = &[
    Item::literal("0.5 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 0.5)])
        .width(0.5),
    Item::literal("1 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 1.0)])
        .width(1.0),
    Item::literal("1.5 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 1.5)])
        .width(1.5),
    Item::literal("2.25 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 2.25)])
        .width(2.25),
    Item::literal("3 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 3.0)])
        .width(3.0),
    Item::literal("4.5 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 4.5)])
        .width(4.5),
    Item::literal("6 pt", ids::SHAPE_SET_STYLE)
        .args(&[num_arg("width", 6.0)])
        .width(6.0),
];

/// The Shapes dropdown: the gallery, then the style submenus.
const SHAPES_MENU: ShapesMenu = ShapesMenu {
    kinds: SHAPE_KINDS,
    fill: ColorMenu {
        split: false,
        arg: "fill",
        colors: COLOR_GRID,
        columns: 10,
        palette: Palette::Theme,
        default: 0xF9A825,
        none: Some(("ribbon-draw-no-fill", "none")),
        none_last: false,
        custom: true,
    },
    outline: ColorMenu {
        split: false,
        arg: "stroke",
        colors: COLOR_GRID,
        columns: 10,
        palette: Palette::Theme,
        default: 0x1F1F1F,
        none: None,
        none_last: false,
        custom: true,
    },
    weights: SHAPE_WEIGHTS,
};

const ADD_TOOLS: &[Item] = &[
    Item::new("ribbon-draw-pen", ids::DRAW_TOOL_ADD).args(&[str_arg("kind", "pen")]),
    Item::new("ribbon-draw-highlighter", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "highlighter")]),
    Item::new("ribbon-draw-pencil", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "pencil")]),
    Item::new("ribbon-draw-rainbow-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "rainbow")]),
    Item::new("ribbon-draw-galaxy-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "galaxy")]),
    Item::new("ribbon-draw-lava-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "lava")]),
    Item::new("ribbon-draw-ocean-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "ocean")]),
    Item::new("ribbon-draw-gold-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "gold")]),
    Item::new("ribbon-draw-silver-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "silver")]),
    Item::new("ribbon-draw-bronze-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "bronze")]),
    Item::new("ribbon-draw-rose-gold-pen", ids::DRAW_TOOL_ADD)
        .args(&[str_arg("kind", "pen"), str_arg("texture", "rose_gold")]),
];

/// The colors of the rule lines and grid: soft grays and hues that read as paper lines.
pub const RULE_LINE_COLORS: &[u32] = &[
    0xB8C4D0, 0x9FB6CD, 0x7BA7D6, 0x9CCBA2, 0xE3B778, 0xE59A9A, 0xB9A3D9, 0xA0A0A0, 0x6F6F6F,
    0x2F2F2F,
];

/// Format Background (Draw tab): the rule lines and grid cards, the rule line color, and the
/// page color.
const FORMAT_BACKGROUND: BackgroundMenu = BackgroundMenu {
    papers: RULE_LINES,
    rule_color: ColorMenu {
        split: false,
        arg: "color",
        colors: RULE_LINE_COLORS,
        columns: 5,
        palette: Palette::Grid,
        default: 0xB8C4D0,
        none: Some(("ribbon-draw-automatic", "none")),
        none_last: false,
        custom: true,
    },
    page_color: ColorMenu {
        split: false,
        arg: "color",
        colors: PAGE_COLOR_GRID,
        columns: 5,
        palette: Palette::Grid,
        default: 0xDCEBF7,
        none: Some(("ribbon-draw-no-color", "none")),
        none_last: false,
        custom: true,
    },
};

/// The Arrange dropdown of the Draw tab: paint order of the selected ink and shapes.
const ARRANGE: &[Item] = &[
    Item::new("ribbon-draw-bring-to-front", ids::DRAW_BRING_TO_FRONT),
    Item::new("ribbon-draw-bring-forward", ids::DRAW_BRING_FORWARD),
    Item::new("ribbon-draw-send-backward", ids::DRAW_SEND_BACKWARD),
    Item::new("ribbon-draw-send-to-back", ids::DRAW_SEND_TO_BACK),
];

const DRAW_GROUPS: &[Group] = &[
    Group {
        name: "ribbon-draw-group-undo",
        columns: &[Column::Stack(&[
            Button::icon("ribbon-draw-undo", Icon::Undo, ids::EDIT_UNDO),
            Button::icon("ribbon-draw-redo", Icon::Redo, ids::EDIT_REDO),
        ])],
    },
    Group {
        name: "ribbon-draw-group-selection",
        // Select is a large button that shows when it is the tool, as in OneNote.
        columns: &[
            Column::Large(Button::large(
                "ribbon-draw-select",
                Icon::Select,
                ids::DRAW_TYPE,
            )),
            Column::Stack(&[
                Button::small("ribbon-draw-lasso-select", Icon::Lasso, ids::DRAW_LASSO),
                Button::small(
                    "ribbon-draw-arrange",
                    Icon::Arrange,
                    ids::DRAW_BRING_FORWARD,
                )
                .dropdown(ARRANGE),
            ]),
        ],
    },
    Group {
        name: "ribbon-draw-group-drawing-tools",
        columns: &[
            Column::Large(
                Button::large("ribbon-draw-eraser", Icon::Eraser, ids::DRAW_ERASER).split(ERASERS),
            ),
            Column::Tools,
            Column::Large(
                Button::large("ribbon-draw-add", Icon::AddTool, ids::DRAW_TOOL_ADD)
                    .dropdown(ADD_TOOLS),
            ),
        ],
    },
    Group {
        name: "ribbon-draw-group-input-mode",
        // Labeled, as OneNote shows Panning Hand.
        columns: &[Column::Stack(&[
            Button::small("ribbon-draw-panning-hand", Icon::PanHand, ids::DRAW_PAN),
            Button::small(
                "ribbon-draw-draw-with-touch",
                Icon::DrawTouch,
                ids::DRAW_TOUCH,
            ),
        ])],
    },
    Group {
        name: "ribbon-draw-group-stencils",
        columns: &[Column::Large(Button::large(
            "ribbon-draw-ruler",
            Icon::Ruler,
            ids::DRAW_RULER,
        ))],
    },
    Group {
        name: "ribbon-draw-group-edit",
        columns: &[
            Column::Large(Button::large(
                "ribbon-draw-insert-space",
                Icon::InsertSpace,
                ids::INSERT_SPACE,
            )),
            Column::Large(
                Button::large(
                    "ribbon-draw-format-background",
                    Icon::FormatBackground,
                    ids::VIEW_RULE_LINES,
                )
                .background(&FORMAT_BACKGROUND),
            ),
        ],
    },
    Group {
        name: "ribbon-draw-group-shapes",
        columns: &[
            Column::Large(
                Button::large("ribbon-draw-shapes", Icon::Shapes, ids::DRAW_SHAPE)
                    .shapes(&SHAPES_MENU),
            ),
            Column::Large(Button::large(
                "ribbon-draw-ink-to-shape",
                Icon::InkToShape,
                ids::DRAW_INK_TO_SHAPE,
            )),
        ],
    },
    Group {
        name: "ribbon-draw-group-text",
        columns: &[Column::Large(Button::large(
            "ribbon-draw-ink-to-text",
            Icon::InkToText,
            ids::DRAW_INK_TO_TEXT,
        ))],
    },
    Group {
        name: "ribbon-draw-group-math",
        columns: &[Column::Large(Button::large(
            "ribbon-draw-ink-to-math",
            Icon::InkToMath,
            ids::DRAW_INK_TO_MATH,
        ))],
    },
    Group {
        name: "ribbon-draw-group-replay",
        columns: &[Column::Large(Button::large(
            "ribbon-draw-ink-replay",
            Icon::InkReplay,
            ids::DRAW_INK_REPLAY,
        ))],
    },
    Group {
        name: "ribbon-draw-group-mode",
        columns: &[Column::Large(Button::large(
            "ribbon-draw-full-page-view",
            Icon::FullPage,
            ids::VIEW_FULL_PAGE,
        ))],
    },
    Group {
        name: "ribbon-draw-group-help",
        columns: &[Column::Large(Button::large(
            "ribbon-draw-ink-help",
            Icon::Help,
            ids::HELP_HELP,
        ))],
    },
];

// History tab

const HISTORY_GROUPS: &[Group] = &[
    Group {
        name: "ribbon-history-group-unread",
        columns: &[
            Column::Large(Button::large(
                "ribbon-history-next-unread",
                Icon::NextUnread,
                ids::HISTORY_NEXT_UNREAD,
            )),
            Column::Stack(&[
                Button::small(
                    "ribbon-history-mark-as-read",
                    Icon::MarkRead,
                    ids::HISTORY_MARK_READ,
                ),
                Button::small(
                    "ribbon-history-show-unread-changes",
                    Icon::ShowUnread,
                    ids::HISTORY_SHOW_UNREAD,
                ),
            ]),
        ],
    },
    Group {
        name: "ribbon-history-group-authors",
        columns: &[
            Column::Large(Button::large(
                "ribbon-history-find-by-author",
                Icon::FindByAuthor,
                ids::HISTORY_FIND_BY_AUTHOR,
            )),
            Column::Large(Button::large(
                "ribbon-history-hide-authors",
                Icon::HideAuthors,
                ids::HISTORY_HIDE_AUTHORS,
            )),
        ],
    },
    Group {
        name: "ribbon-history-group-history",
        columns: &[
            Column::Large(Button::large(
                "ribbon-history-page-versions",
                Icon::PageVersions,
                ids::HISTORY_PAGE_VERSIONS,
            )),
            Column::Large(Button::large(
                "ribbon-history-notebook-recycle-bin",
                Icon::RecycleBin,
                ids::HISTORY_RECYCLE_BIN,
            )),
            Column::Large(Button::large(
                "ribbon-history-recent-edits",
                Icon::RecentEdits,
                ids::HISTORY_RECENT_EDITS,
            )),
        ],
    },
];

// Review tab

const REVIEW_GROUPS: &[Group] = &[
    Group {
        name: "ribbon-review-group-spelling",
        columns: &[
            Column::Large(Button::large(
                "ribbon-review-spelling",
                Icon::Spelling,
                ids::REVIEW_SPELLING,
            )),
            Column::Stack(&[Button::small(
                "ribbon-review-thesaurus",
                Icon::Thesaurus,
                ids::REVIEW_THESAURUS,
            )]),
        ],
    },
    Group {
        name: "ribbon-review-group-language",
        columns: &[Column::Large(Button::large(
            "ribbon-review-language",
            Icon::Language,
            ids::REVIEW_LANGUAGE,
        ))],
    },
    Group {
        name: "ribbon-review-group-section",
        columns: &[
            Column::Large(Button::large(
                "ribbon-review-password",
                Icon::Password,
                ids::REVIEW_PASSWORD,
            )),
            Column::Stack(&[Button::small(
                "ribbon-review-lock-all",
                Icon::LockAll,
                ids::REVIEW_LOCK_ALL,
            )]),
        ],
    },
    Group {
        name: "ribbon-review-group-notes",
        columns: &[Column::Large(Button::large(
            "ribbon-review-linked-notes",
            Icon::LinkedNotes,
            ids::REVIEW_LINKED_NOTES,
        ))],
    },
];

// Table Layout tab (contextual: shown while the caret is in a table, PR 3.4)

const TABLE_SELECT_ITEMS: &[Item] = &[
    Item::new("ribbon-table-select-cell", ids::TABLE_SELECT_CELL),
    Item::new("ribbon-table-select-row", ids::TABLE_SELECT_ROW),
    Item::new("ribbon-table-select-column", ids::TABLE_SELECT_COLUMN),
    Item::new("ribbon-table-select-table", ids::TABLE_SELECT),
];

const TABLE_DELETE_ITEMS: &[Item] = &[
    Item::new("ribbon-table-delete-columns", ids::TABLE_DELETE_COLUMNS),
    Item::new("ribbon-table-delete-rows", ids::TABLE_DELETE_ROWS),
    Item::new("ribbon-table-delete-table", ids::TABLE_DELETE),
];

const TABLE_GROUPS: &[Group] = &[
    Group {
        name: "ribbon-table-group-table",
        columns: &[
            Column::Large(
                Button::large("ribbon-table-select", Icon::SelectTable, ids::TABLE_SELECT)
                    .dropdown(TABLE_SELECT_ITEMS),
            ),
            Column::Large(Button::large(
                "ribbon-table-header-row",
                Icon::HeaderRow,
                ids::TABLE_HEADER_ROW,
            )),
        ],
    },
    Group {
        name: "ribbon-table-group-rows-and-columns",
        columns: &[
            Column::Large(
                Button::large(
                    "ribbon-table-delete",
                    Icon::DeleteRows,
                    ids::TABLE_DELETE_ROWS,
                )
                .dropdown(TABLE_DELETE_ITEMS),
            ),
            Column::Stack(&[
                Button::small(
                    "ribbon-table-insert-above",
                    Icon::InsertAbove,
                    ids::TABLE_INSERT_ABOVE,
                ),
                Button::small(
                    "ribbon-table-insert-below",
                    Icon::InsertBelow,
                    ids::TABLE_INSERT_BELOW,
                ),
            ]),
            Column::Stack(&[
                Button::small(
                    "ribbon-table-insert-left",
                    Icon::InsertLeft,
                    ids::TABLE_INSERT_LEFT,
                ),
                Button::small(
                    "ribbon-table-insert-right",
                    Icon::InsertRight,
                    ids::TABLE_INSERT_RIGHT,
                ),
            ]),
        ],
    },
    Group {
        name: "ribbon-table-group-alignment",
        columns: &[Column::Stack(&[
            Button::small("ribbon-table-align-left", Icon::AlignLeft, ids::TABLE_ALIGN)
                .args(&[str_arg("align", "left")]),
            Button::small(
                "ribbon-table-align-center",
                Icon::AlignCenter,
                ids::TABLE_ALIGN,
            )
            .args(&[str_arg("align", "center")]),
            Button::small(
                "ribbon-table-align-right",
                Icon::AlignRight,
                ids::TABLE_ALIGN,
            )
            .args(&[str_arg("align", "right")]),
        ])],
    },
];

// View tab

pub(crate) const RULE_LINES: &[Item] = &[
    Item::new("ribbon-view-none", ids::VIEW_RULE_LINES).args(&[str_arg("style", "none")]),
    Item::new("ribbon-view-narrow-ruled", ids::VIEW_RULE_LINES).args(&[str_arg("style", "narrow")]),
    Item::new("ribbon-view-college-ruled", ids::VIEW_RULE_LINES)
        .args(&[str_arg("style", "college")]),
    Item::new("ribbon-view-standard-ruled", ids::VIEW_RULE_LINES)
        .args(&[str_arg("style", "standard")]),
    Item::new("ribbon-view-wide-ruled", ids::VIEW_RULE_LINES).args(&[str_arg("style", "wide")]),
    Item::new("ribbon-view-small-grid", ids::VIEW_RULE_LINES)
        .args(&[str_arg("style", "grid_small")]),
    Item::new("ribbon-view-medium-grid", ids::VIEW_RULE_LINES)
        .args(&[str_arg("style", "grid_medium")]),
    Item::new("ribbon-view-large-grid", ids::VIEW_RULE_LINES)
        .args(&[str_arg("style", "grid_large")]),
    Item::new("ribbon-view-very-large-grid", ids::VIEW_RULE_LINES)
        .args(&[str_arg("style", "grid_xlarge")]),
    Item::new("ribbon-view-dotted", ids::VIEW_RULE_LINES).args(&[str_arg("style", "dotted")]),
];

pub(crate) const PAPER_SIZES: &[Item] = &[
    Item::new("ribbon-view-auto", ids::VIEW_PAPER_SIZE).args(&[str_arg("size", "auto")]),
    Item::literal("Letter", ids::VIEW_PAPER_SIZE).args(&[str_arg("size", "letter")]),
    Item::literal("Legal", ids::VIEW_PAPER_SIZE).args(&[str_arg("size", "legal")]),
    Item::literal("A4", ids::VIEW_PAPER_SIZE).args(&[str_arg("size", "a4")]),
    Item::literal("A5", ids::VIEW_PAPER_SIZE).args(&[str_arg("size", "a5")]),
];

pub(crate) const ZOOM_LEVELS: &[Item] = &[
    Item::literal("50%", ids::VIEW_ZOOM).args(&[int_arg("percent", 50)]),
    Item::literal("75%", ids::VIEW_ZOOM).args(&[int_arg("percent", 75)]),
    Item::literal("100%", ids::VIEW_ZOOM).args(&[int_arg("percent", 100)]),
    Item::literal("125%", ids::VIEW_ZOOM).args(&[int_arg("percent", 125)]),
    Item::literal("150%", ids::VIEW_ZOOM).args(&[int_arg("percent", 150)]),
    Item::literal("200%", ids::VIEW_ZOOM).args(&[int_arg("percent", 200)]),
];

const THEMES: &[Item] = &[
    Item::literal("OneNote 2016", ids::VIEW_THEME_SET).args(&[str_arg("preset", "onenote2016")]),
    Item::literal("OneNote 2019", ids::VIEW_THEME_SET).args(&[str_arg("preset", "onenote2019")]),
    Item::literal("OneNote 2021", ids::VIEW_THEME_SET).args(&[str_arg("preset", "onenote2021")]),
    Item::literal("Microsoft 365", ids::VIEW_THEME_SET).args(&[str_arg("preset", "m365")]),
];

const MODES: &[Item] = &[
    Item::new("ribbon-view-light", ids::VIEW_MODE_SET).args(&[str_arg("mode", "light")]),
    Item::new("ribbon-view-dark", ids::VIEW_MODE_SET).args(&[str_arg("mode", "dark")]),
    Item::new("ribbon-view-use-system-setting", ids::VIEW_MODE_SET)
        .args(&[str_arg("mode", "system")]),
];

const VIEW_GROUPS: &[Group] = &[
    Group {
        name: "ribbon-view-group-views",
        columns: &[
            Column::Large(Button::large(
                "ribbon-view-normal-view",
                Icon::NormalView,
                ids::VIEW_NORMAL,
            )),
            Column::Large(Button::large(
                "ribbon-view-full-page-view",
                Icon::FullPage,
                ids::VIEW_FULL_PAGE,
            )),
            Column::Large(Button::large(
                "ribbon-view-dock-to-desktop",
                Icon::Dock,
                ids::VIEW_DOCK,
            )),
            Column::Large(Button::large(
                "ribbon-view-navigation-panes",
                Icon::Navigation,
                ids::VIEW_NAVIGATION_TOGGLE,
            )),
        ],
    },
    Group {
        name: "ribbon-view-group-page-setup",
        columns: &[
            Column::Large(
                Button::large(
                    "ribbon-view-page-color",
                    Icon::PageColor,
                    ids::VIEW_PAGE_COLOR,
                )
                .colors(ColorMenu {
                    split: false,
                    arg: "color",
                    colors: PAGE_COLOR_GRID,
                    columns: 5,
                    palette: Palette::Grid,
                    default: 0xDCEBF7,
                    none: Some(("ribbon-view-no-color", "none")),
                    none_last: false,
                    custom: true,
                }),
            ),
            Column::Large(
                Button::large(
                    "ribbon-view-rule-lines",
                    Icon::RuleLines,
                    ids::VIEW_RULE_LINES,
                )
                .papers(RULE_LINES),
            ),
            Column::Stack(&[
                Button::small(
                    "ribbon-view-hide-page-title",
                    Icon::HideTitle,
                    ids::VIEW_HIDE_TITLE,
                ),
                Button::small(
                    "ribbon-view-paper-size",
                    Icon::PaperSize,
                    ids::VIEW_PAPER_SIZE,
                )
                .dropdown(PAPER_SIZES),
            ]),
        ],
    },
    Group {
        name: "ribbon-view-group-zoom",
        columns: &[
            Column::Stack(&[
                Button::small("ribbon-view-zoom-out", Icon::ZoomOut, ids::VIEW_ZOOM_OUT),
                Button::small("ribbon-view-zoom-in", Icon::ZoomIn, ids::VIEW_ZOOM_IN),
            ]),
            Column::Large(
                Button::large("ribbon-view-zoom", Icon::Zoom, ids::VIEW_ZOOM).dropdown(ZOOM_LEVELS),
            ),
            Column::Stack(&[
                Button::small("ribbon-view-100", Icon::ZoomActual, ids::VIEW_ZOOM_ACTUAL),
                Button::small(
                    "ribbon-view-page-width",
                    Icon::PageWidth,
                    ids::VIEW_ZOOM_PAGE_WIDTH,
                ),
            ]),
        ],
    },
    Group {
        name: "ribbon-view-group-snap",
        columns: &[Column::Stack(&[
            Button::small(
                "ribbon-view-snap-to-grid",
                Icon::SnapGrid,
                ids::VIEW_SNAP_TO_GRID,
            ),
            Button::small(
                "ribbon-view-alignment-guides",
                Icon::Guides,
                ids::VIEW_ALIGNMENT_GUIDES,
            ),
        ])],
    },
    Group {
        name: "ribbon-view-group-window",
        columns: &[
            Column::Large(Button::large(
                "ribbon-view-new-window",
                Icon::NewWindow,
                ids::VIEW_NEW_WINDOW,
            )),
            Column::Large(Button::large(
                "ribbon-view-new-docked-window",
                Icon::NewDockedWindow,
                ids::VIEW_NEW_DOCKED_WINDOW,
            )),
        ],
    },
    Group {
        name: "ribbon-view-group-theme",
        columns: &[
            Column::Large(
                Button::large("ribbon-view-theme", Icon::Theme, ids::VIEW_THEME_SET)
                    .dropdown(THEMES),
            ),
            Column::Large(
                Button::large(
                    "ribbon-view-dark-mode",
                    Icon::DarkMode,
                    ids::VIEW_MODE_TOGGLE,
                )
                .split(MODES),
            ),
        ],
    },
];

// Help tab

const HELP_GROUPS: &[Group] = &[Group {
    name: "ribbon-help-group-help",
    columns: &[
        Column::Large(Button::large(
            "ribbon-help-help",
            Icon::Help,
            ids::HELP_HELP,
        )),
        Column::Large(Button::large(
            "ribbon-help-support",
            Icon::Support,
            ids::HELP_SUPPORT,
        )),
        Column::Large(Button::large(
            "ribbon-help-feedback",
            Icon::Feedback,
            ids::HELP_FEEDBACK,
        )),
        Column::Large(Button::large(
            "ribbon-help-show-training",
            Icon::Training,
            ids::HELP_TRAINING,
        )),
        Column::Large(Button::large(
            "ribbon-help-whats-new",
            Icon::WhatsNew,
            ids::HELP_WHATS_NEW,
        )),
    ],
}];

/// Every ribbon tab, in OneNote order.
pub static TABS: &[Tab] = &[
    Tab {
        name: "ribbon-tab-file",
        key: "F",
        kind: TabKind::Backstage(BACKSTAGE),
    },
    Tab {
        name: "ribbon-tab-home",
        key: "H",
        kind: TabKind::Groups(&[CLIPBOARD, BASIC_TEXT, STYLES, TAGS, EMAIL, MEETINGS]),
    },
    Tab {
        name: "ribbon-tab-insert",
        key: "N",
        kind: TabKind::Groups(INSERT_GROUPS),
    },
    Tab {
        name: "ribbon-tab-draw",
        key: "D",
        kind: TabKind::Groups(DRAW_GROUPS),
    },
    Tab {
        name: "ribbon-tab-history",
        key: "S",
        kind: TabKind::Groups(HISTORY_GROUPS),
    },
    Tab {
        name: "ribbon-tab-review",
        key: "R",
        kind: TabKind::Groups(REVIEW_GROUPS),
    },
    Tab {
        name: "ribbon-tab-view",
        key: "W",
        kind: TabKind::Groups(VIEW_GROUPS),
    },
    Tab {
        name: "ribbon-tab-help",
        key: "Y",
        kind: TabKind::Groups(HELP_GROUPS),
    },
];

/// Tabs that appear only while they apply, after the Help tab. Their index in the tab strip is
/// `TABS.len()` plus their place here. The table layout tab shows while the caret is in a table.
pub static CONTEXT_TABS: &[Tab] = &[Tab {
    name: "ribbon-tab-table-layout",
    // Key tips cover the tabs of [`TABS`] only.
    key: "",
    kind: TabKind::Groups(TABLE_GROUPS),
}];

/// The tab at strip `index`: a tab of [`TABS`], or a contextual one after them.
pub fn tab_at(index: usize) -> Option<&'static Tab> {
    TABS.get(index)
        .or_else(|| CONTEXT_TABS.get(index.checked_sub(TABS.len())?))
}

/// Index in the tab strip of the table layout tab.
pub fn table_tab() -> usize {
    TABS.len()
}

/// The Shapes gallery's items, for the gallery test.
#[cfg(test)]
pub(super) fn shape_gallery_items() -> &'static [Item] {
    SHAPE_KINDS
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use notecraft_engine::cmd::{ArgKind, CommandSpec, Registry};

    use super::*;

    /// What a click sends: the commands of buttons that run their own command, and of
    /// every menu item and backstage entry. A dropdown button only opens its menu.
    fn dispatched() -> Vec<(&'static str, CommandId, Vec<Arg>)> {
        let mut out = Vec::new();
        for tab in TABS.iter().chain(CONTEXT_TABS) {
            match tab.kind {
                TabKind::Backstage(items) => {
                    out.extend(items.iter().map(|i| (i.label, i.command, i.args.to_vec())));
                }
                TabKind::Groups(groups) => {
                    for group in groups {
                        for button in group.buttons() {
                            if button.menu.is_none() || button.menu.is_split() {
                                out.push((button.label, button.command, button.args.to_vec()));
                            }
                            let items = button.menu.items();
                            out.extend(items.iter().map(|i| (i.label, i.command, i.args.to_vec())));
                            match button.menu {
                                Menu::Colors(colors) => {
                                    let standard = match colors.palette {
                                        Palette::Theme => STANDARD_COLORS,
                                        Palette::Grid => &[],
                                    };
                                    for &rgb in colors.colors.iter().chain(standard) {
                                        let value: &'static str =
                                            Box::leak(format!("#{rgb:06X}").into_boxed_str());
                                        out.push((
                                            button.label,
                                            button.command,
                                            vec![str_arg(colors.arg, value)],
                                        ));
                                    }
                                    if let Some((_, none)) = colors.none {
                                        out.push((
                                            button.label,
                                            button.command,
                                            vec![str_arg(colors.arg, none)],
                                        ));
                                    }
                                }
                                Menu::TableGrid => {
                                    out.push((
                                        button.label,
                                        button.command,
                                        vec![int_arg("rows", 3), int_arg("columns", 4)],
                                    ));
                                    out.push((button.label, button.command, Vec::new()));
                                }
                                Menu::Shapes(menu) => {
                                    out.extend(
                                        menu.weights
                                            .iter()
                                            .map(|i| (i.label, i.command, i.args.to_vec())),
                                    );
                                    for colors in [menu.fill, menu.outline] {
                                        for &rgb in colors.colors {
                                            let value: &'static str =
                                                Box::leak(format!("#{rgb:06X}").into_boxed_str());
                                            out.push((
                                                button.label,
                                                ids::SHAPE_SET_STYLE,
                                                vec![str_arg(colors.arg, value)],
                                            ));
                                        }
                                        if let Some((_, none)) = colors.none {
                                            out.push((
                                                button.label,
                                                ids::SHAPE_SET_STYLE,
                                                vec![str_arg(colors.arg, none)],
                                            ));
                                        }
                                    }
                                }
                                Menu::Background(menu) => {
                                    for (colors, command) in [
                                        (menu.rule_color, ids::VIEW_RULE_LINE_COLOR),
                                        (menu.page_color, ids::VIEW_PAGE_COLOR),
                                    ] {
                                        for &rgb in colors.colors {
                                            let value: &'static str =
                                                Box::leak(format!("#{rgb:06X}").into_boxed_str());
                                            out.push((
                                                button.label,
                                                command,
                                                vec![str_arg(colors.arg, value)],
                                            ));
                                        }
                                    }
                                }
                                Menu::None
                                | Menu::Split(_)
                                | Menu::Dropdown(_)
                                | Menu::Papers(_)
                                | Menu::Combo(_) => {}
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn accepts(kind: ArgKind, value: ArgValue) -> bool {
        matches!(
            (kind, value),
            (ArgKind::String, ArgValue::Str(_))
                | (ArgKind::Integer, ArgValue::Int(_))
                | (ArgKind::Number, ArgValue::Int(_) | ArgValue::Num(_))
        )
    }

    fn check_args(label: &str, spec: &CommandSpec, args: &[Arg]) {
        for arg in args {
            let declared = spec.args_schema.iter().find(|a| a.name == arg.name);
            let declared = declared
                .unwrap_or_else(|| panic!("{label}: {} has no argument {}", spec.id, arg.name));
            assert!(
                accepts(declared.kind, arg.value),
                "{label}: {} type",
                arg.name
            );
        }
        for required in spec.args_schema.iter().filter(|a| a.required) {
            assert!(
                args.iter().any(|a| a.name == required.name),
                "{label}: {} needs {}",
                spec.id,
                required.name
            );
        }
    }

    #[test]
    fn every_ribbon_button_maps_to_a_registered_command() {
        let registry = Registry::builtin();
        for (label, command, _) in all_commands() {
            assert!(!label.trim().is_empty(), "{command} has an empty label");
            assert!(
                registry.get(command.as_str()).is_some(),
                "{label}: {command} is not registered"
            );
        }
    }

    #[test]
    fn every_click_sends_arguments_the_command_accepts() {
        let registry = Registry::builtin();
        for (label, command, args) in dispatched() {
            let spec = registry.get(command.as_str()).unwrap();
            check_args(label, spec, &args);
        }
    }

    /// Every tab, group, button, and menu item names a message in the string table (a typo in
    /// an id would show the id on screen).
    #[test]
    fn every_ribbon_label_is_in_the_string_table() {
        let mut missing = Vec::new();
        let mut check = |id: &str| {
            if !notecraft_i18n::has(id) {
                missing.push(id.to_owned());
            }
        };
        for tab in TABS.iter().chain(CONTEXT_TABS) {
            check(tab.name);
            match tab.kind {
                TabKind::Backstage(items) => items.iter().for_each(|i| check(i.label)),
                TabKind::Groups(groups) => {
                    for group in groups {
                        check(group.name);
                        for button in group.buttons() {
                            check(button.label);
                            for item in button.menu.items().iter().filter(|i| !i.literal) {
                                check(item.label);
                            }
                            if let Menu::Colors(colors) = button.menu {
                                if let Some((none, _)) = colors.none {
                                    check(none);
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(missing, Vec::<String>::new());
    }

    #[test]
    fn tabs_follow_onenote_and_labels_are_unique_per_group() {
        let names: Vec<String> = TABS.iter().map(|tab| tab.title()).collect();
        let onenote = [
            "File", "Home", "Insert", "Draw", "History", "Review", "View", "Help",
        ];
        assert!(names.iter().all(|name| onenote.contains(&name.as_str())));
        assert_eq!(names.first().map(String::as_str), Some("File"));
        for tab in TABS {
            if let TabKind::Groups(groups) = tab.kind {
                for group in groups {
                    let mut seen = BTreeSet::new();
                    for button in group.buttons() {
                        assert!(
                            seen.insert(button.label),
                            "{} twice in {}",
                            button.text(),
                            group.title()
                        );
                    }
                }
            }
        }
    }

    /// Every gallery column of every tab.
    fn galleries() -> Vec<&'static Gallery> {
        let mut out = Vec::new();
        for tab in TABS {
            if let TabKind::Groups(groups) = tab.kind {
                for group in groups {
                    for column in group.columns {
                        if let Column::Gallery(gallery) = column {
                            out.push(gallery);
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn galleries_are_backed_by_a_dropdown_whose_items_are_all_dispatched() {
        let found = galleries();
        assert_eq!(found.len(), 2);
        let dispatched = dispatched();
        for gallery in found {
            assert!(matches!(gallery.button.menu, Menu::Dropdown(_)));
            assert!(gallery.visible >= 1);
            assert!(gallery.entries().len() >= gallery.visible);
            assert!(gallery.entries().len() <= gallery.items().len());
            for item in gallery.items() {
                assert!(
                    dispatched
                        .iter()
                        .any(|(label, command, _)| *label == item.label
                            && *command == item.command),
                    "{} is not covered",
                    item.label
                );
            }
            assert!(gallery
                .button
                .menu
                .items()
                .iter()
                .all(|i| !i.label.is_empty()));
        }
    }

    #[test]
    fn color_grids_are_full_and_distinct() {
        assert_eq!(COLOR_GRID.len(), 50);
        for grid in [
            COLOR_GRID,
            HIGHLIGHT_GRID,
            PAGE_COLOR_GRID,
            RULE_LINE_COLORS,
        ] {
            let unique: BTreeSet<u32> = grid.iter().copied().collect();
            assert_eq!(unique.len(), grid.len());
            assert!(grid.iter().all(|&rgb| rgb <= 0xFF_FF_FF));
        }
    }

    #[test]
    fn args_become_a_json_object() {
        assert_eq!(args_value(&[]), Value::Null);
        let value = args_value(&[str_arg("style", "heading1"), num_arg("points", 11.0)]);
        assert_eq!(
            value,
            serde_json::json!({ "style": "heading1", "points": 11.0 })
        );
    }
}

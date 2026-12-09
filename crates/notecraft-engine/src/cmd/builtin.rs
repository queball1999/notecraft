//! The built-in command table: label, description, arguments, and default shortcut for
//! every id in [`ids`]. Commands whose engine work is not done yet are Coming Soon; a
//! feature PR flips its command to Ready and adds its handler to [`HANDLERS`].

use super::dialog;
use super::ink_shape;
use super::page;
use super::replay;
use super::search;
use super::select;
use super::shape;
use super::touch;
use super::{
    attach, canvas, draw, edit, equation, export, file, find, format, history, ids, layout, links,
    markdown_export, nav, onenote, onenote_export, onenote_format, print, spell, stamp, structure,
    table, tag_summary, tags, templates, text, theme, url, window, ArgKind, ArgSpec, CommandId,
    CommandSpec, Handler,
};

const FIND_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "query",
    ArgKind::String,
    "The text to find; omitted keeps the last one.",
)];
const FIND_QUERY_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "query",
    ArgKind::String,
    "The text to find (case-insensitive); empty clears it.",
)];
const SET_CARET_ARGS: &[ArgSpec] = &[
    ArgSpec::required("at", ArgKind::Integer, "Byte offset in the page text."),
    ArgSpec::optional("extend", ArgKind::Bool, "Extend the selection instead."),
    ArgSpec::optional(
        "select",
        ArgKind::String,
        "word or line, around the offset.",
    ),
];
const MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "motion",
        ArgKind::String,
        "left, right, word_left, word_right, line_start, line_end, start, or end.",
    ),
    ArgSpec::optional("extend", ArgKind::Bool, "Extend the selection."),
];
const INSERT_ARGS: &[ArgSpec] = &[
    ArgSpec::required("text", ArgKind::String, "The text to type."),
    ArgSpec::optional(
        "typing",
        ArgKind::Bool,
        "Keystrokes: coalesce into word-sized undo steps.",
    ),
];
const DELETE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("direction", ArgKind::String, "backward or forward."),
    ArgSpec::optional("unit", ArgKind::String, "char (default) or word."),
];
const ENTER_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "soft",
    ArgKind::Bool,
    "A line break inside the paragraph.",
)];
const TAB_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "shift",
    ArgKind::Bool,
    "Move out a level instead of in.",
)];
const POINT_ARGS: &[ArgSpec] = &[
    ArgSpec::required("x", ArgKind::Number, "Page x in pixels at 96 per inch."),
    ArgSpec::required("y", ArgKind::Number, "Page y in pixels at 96 per inch."),
];
const CONTAINER_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("id", ArgKind::String, "The container id."),
    ArgSpec::required("x", ArgKind::Number, "Page x of the top left corner."),
    ArgSpec::required("y", ArgKind::Number, "Page y of the top left corner."),
];
const CONTAINER_RESIZE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("id", ArgKind::String, "The container id."),
    ArgSpec::required("width", ArgKind::Number, "Width in page pixels."),
];
const PASTE_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "text",
    ArgKind::String,
    "The text to paste; the front end passes the clipboard text.",
)];
const NOTEBOOK_PATH_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "path",
    ArgKind::String,
    "Notebook folder; the app asks with a folder picker when omitted.",
)];
const FILE_PATH_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "path",
    ArgKind::String,
    "A .md or .notecraft file; the app asks with a file picker when omitted.",
)];
const EXPORT_PDF_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "scope",
        ArgKind::String,
        "page (the page shown, the default) or section (every page of the section shown).",
    ),
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "The PDF file to write; the app asks with a save dialog when omitted. A name with no extension gets .pdf.",
    ),
    ArgSpec::optional(
        "paper",
        ArgKind::String,
        "auto (each page's own paper, the default), letter, legal, a4, or a5.",
    ),
    ArgSpec::optional(
        "orientation",
        ArgKind::String,
        "portrait (the default) or landscape.",
    ),
    ArgSpec::optional(
        "include_title",
        ArgKind::Bool,
        "Print the page title and date at the top of each page (true by default).",
    ),
    ArgSpec::optional(
        "paper_lines",
        ArgKind::Bool,
        "Print the page's rule lines or grid behind the content (false by default).",
    ),
    ArgSpec::optional(
        "page_color",
        ArgKind::Bool,
        "Print the page's background color (false by default).",
    ),
];
/// The arguments both print commands share: what to print and how it sits on the paper.
macro_rules! print_job_args {
    ($($extra:expr),* $(,)?) => {
        &[
            ArgSpec::optional(
                "scope",
                ArgKind::String,
                "page (the page shown, the default) or section (the pages of the section shown).",
            ),
            ArgSpec::optional(
                "pages",
                ArgKind::String,
                "With scope section: the pages to print by position in the section, such as 1-3, 5. All pages when omitted.",
            ),
            ArgSpec::optional(
                "paper",
                ArgKind::String,
                "auto (each page's own paper, the default), letter, legal, a4, or a5.",
            ),
            ArgSpec::optional(
                "orientation",
                ArgKind::String,
                "portrait (the default) or landscape.",
            ),
            ArgSpec::optional(
                "scale",
                ArgKind::String,
                "fit (shrink to the page width, the default), actual (100 percent), or percent (with the percent argument).",
            ),
            ArgSpec::optional(
                "percent",
                ArgKind::Number,
                "With scale percent: 10 to 400.",
            ),
            ArgSpec::optional(
                "include_title",
                ArgKind::Bool,
                "Print the page title and date at the top of each page (true by default).",
            ),
            ArgSpec::optional(
                "paper_lines",
                ArgKind::Bool,
                "Print the page's rule lines or grid behind the content (false by default).",
            ),
            ArgSpec::optional(
                "page_color",
                ArgKind::Bool,
                "Print the page's background color (false by default).",
            ),
            $($extra),*
        ]
    };
}
const PRINT_ARGS: &[ArgSpec] = print_job_args![
    ArgSpec::optional(
        "printer",
        ArgKind::String,
        "The printer's name. The job goes to the app's print outbox. Give this or path; with neither, the app opens the print dialog.",
    ),
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "Print to file: the .pdf file to write, instead of a printer.",
    ),
    ArgSpec::optional("copies", ArgKind::Integer, "1 to 999 (1 by default)."),
    ArgSpec::optional(
        "duplex",
        ArgKind::String,
        "default (the printer's setting, the default), off, long (flip on the long edge), or short.",
    ),
    ArgSpec::optional(
        "grayscale",
        ArgKind::Bool,
        "Print in black and white (false by default).",
    ),
];
const PRINT_PREVIEW_ARGS: &[ArgSpec] = print_job_args![];
const EXPORT_HTML_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "scope",
        ArgKind::String,
        "page (the page shown, the default) or section (every page of the section shown).",
    ),
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "The HTML file to write; the app asks with a save dialog when omitted. A name with no extension gets .html.",
    ),
    ArgSpec::optional(
        "include_title",
        ArgKind::Bool,
        "Write the page title and date at the top of each page (true by default).",
    ),
    ArgSpec::optional(
        "page_style",
        ArgKind::Bool,
        "Follow the page's background color and rule lines (true by default).",
    ),
];
const EXPORT_ZIP_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "path",
    ArgKind::String,
    "The zip file to write; the app asks with a save dialog when omitted. A name with no extension gets .zip.",
)];
const IMPORT_ONENOTE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "The OneNote file to convert: .one, .onetoc2, or .onepkg. The app asks with a picker when omitted.",
    ),
    ArgSpec::optional(
        "out",
        ArgKind::String,
        "The new notebook folder; it must not exist or must be empty. The app asks where to put it when omitted.",
    ),
    ArgSpec::optional(
        "open",
        ArgKind::Bool,
        "Open the new notebook afterwards (true by default).",
    ),
];
const EXPORT_ONENOTE_REPORT_ARG: ArgSpec = ArgSpec::optional(
    "report",
    ArgKind::String,
    "A text file to write the export report to (what OneNote's format could not express).",
);
const EXPORT_ONENOTE_SECTION_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "The .one file to write; the app asks with a save dialog when omitted. A name with no extension gets .one.",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "The section folder path or id (the section shown by default).",
    ),
    EXPORT_ONENOTE_REPORT_ARG,
];
const EXPORT_ONENOTE_PACKAGE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "The .onepkg file to write; the app asks with a save dialog when omitted. A name with no extension gets .onepkg.",
    ),
    ArgSpec::optional(
        "compress",
        ArgKind::Bool,
        "Compress the package (true by default).",
    ),
    EXPORT_ONENOTE_REPORT_ARG,
];
const EXPORT_ONENOTE_NOTEBOOK_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "A new or empty folder for the OneNote files; the app asks when omitted.",
    ),
    EXPORT_ONENOTE_REPORT_ARG,
];
const SAVE_AS_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "Where to save the copy; the app asks when omitted. A folder for markdown or onenote-notebook, a file for the others.",
    ),
    ArgSpec::optional(
        "format",
        ArgKind::String,
        "markdown (a notebook folder), markdown-section (a section folder), markdown-page (a page file), onenote-section, onenote-package, or onenote-notebook (a folder of OneNote files). The markdown formats are copies; Save As Markdown (file.save_as_markdown) also opens the copy.",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "For onenote-section and markdown-section: the section folder path or id (the section shown by default).",
    ),
    ArgSpec::optional(
        "page",
        ArgKind::String,
        "For markdown-page: the page id or path (the page shown by default).",
    ),
    EXPORT_ONENOTE_REPORT_ARG,
];
const EXPORT_MARKDOWN_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "scope",
        ArgKind::String,
        "page (the default), section, or notebook.",
    ),
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "A page: the .md file to write (a folder of that name when the page has attachments). A section or notebook: a new or empty folder. The app asks when omitted.",
    ),
    ArgSpec::optional(
        "page",
        ArgKind::String,
        "For scope page: the page id or path (the page shown by default).",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "For scope section: the section id or folder path (the section shown by default).",
    ),
    ArgSpec::optional(
        "report",
        ArgKind::String,
        "A text file to write the export report to (what Markdown has no form for).",
    ),
];
const SAVE_AS_MARKDOWN_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "A new or empty folder for the Markdown notebook; the app asks when omitted.",
    ),
    ArgSpec::optional(
        "report",
        ArgKind::String,
        "A text file to write the export report to (what Markdown has no form for).",
    ),
];
const NOTEBOOK_ID_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "id",
    ArgKind::String,
    "The notebook id; the notebook shown when omitted.",
)];
const NOTEBOOK_CONVERT_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "to",
        ArgKind::String,
        "markdown or onenote: the storage format to switch the notebook to.",
    ),
    ArgSpec::optional(
        "yes",
        ArgKind::Bool,
        "Convert now. Without it the command only returns the conversion report (a preflight) and changes nothing.",
    ),
    ArgSpec::optional(
        "backup",
        ArgKind::Bool,
        "Make a backup first (true by default; the zip goes beside the notebook, or into the notebook's NoteCraft data folder (history/convert) when that cannot be written; the conversion stops when neither works).",
    ),
    ArgSpec::optional(
        "report_page",
        ArgKind::Bool,
        "Add a \"Conversion report\" page to the notebook (true by default).",
    ),
];
const PAGE_ARG_ONLY: &[ArgSpec] = &[ArgSpec::optional(
    "page",
    ArgKind::String,
    "The page id (the page shown by default).",
)];
const RECENT_REMOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "path",
        ArgKind::String,
        "The path of the recent entry to remove.",
    ),
    ArgSpec::optional(
        "kind",
        ArgKind::String,
        "notebook or page; both entries with the path go when omitted.",
    ),
];
const INSERT_PATH_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "The file to insert; the app asks with a file picker when omitted.",
    ),
    ArgSpec::optional(
        "x",
        ArgKind::Number,
        "Page x of the top-left corner (with y): the click or drop point. Without a point the object flows with the text.",
    ),
    ArgSpec::optional("y", ArgKind::Number, "Page y of the top-left corner (with x)."),
];
const PASTE_PICTURE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "path",
        ArgKind::String,
        "A picture file; the app uses the picture on the clipboard when omitted.",
    ),
    ArgSpec::optional(
        "x",
        ArgKind::Number,
        "Page x of the top-left corner (with y): where the picture is placed. Without a point it flows with the text.",
    ),
    ArgSpec::optional("y", ArgKind::Number, "Page y of the top-left corner (with x)."),
];
const OBJECT_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "src",
        ArgKind::String,
        "The link as written in the page, such as attachments/a1b2c3-photo.png.",
    ),
    ArgSpec::required("x", ArgKind::Number, "Page x of the top-left corner."),
    ArgSpec::required("y", ArgKind::Number, "Page y of the top-left corner."),
    ArgSpec::optional(
        "nth",
        ArgKind::Integer,
        "Which occurrence of this link, counting from 0 in page order (default 0).",
    ),
];
const ATTACHMENT_SRC_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "src",
    ArgKind::String,
    "The link of the attachment as written in the page, such as attachments/a1b2c3-budget.xlsx.",
)];
const PICTURE_RESIZE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "src",
        ArgKind::String,
        "The link of the picture as written in the page, such as attachments/a1b2c3-photo.png.",
    ),
    ArgSpec::required(
        "width",
        ArgKind::Integer,
        "The display width in page units, 16 to 4096; 0 puts the picture back to its natural size.",
    ),
    ArgSpec::optional(
        "nth",
        ArgKind::Integer,
        "Which picture with this link, counting from 0 in page order (default 0).",
    ),
];
const NAV_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "id",
    ArgKind::String,
    "The notebook, section, or page id.",
)];
const OPTIONAL_ID_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "id",
    ArgKind::String,
    "The notebook, section, or page id; the one shown when omitted.",
)];
const RENAME_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The notebook, section, or page id; the one shown when omitted.",
    ),
    ArgSpec::optional(
        "name",
        ArgKind::String,
        "The new name; the app asks for it when omitted.",
    ),
];
const SET_COLOR_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The notebook or section id; the one shown when omitted.",
    ),
    ArgSpec::required("color", ArgKind::String, "Color as #RRGGBB."),
];
const NEW_PAGE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "title",
        ArgKind::String,
        "The page title; Untitled Page when omitted.",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "The section id; the section shown when omitted.",
    ),
];
const NEW_SECTION_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "name",
        ArgKind::String,
        "The name; New Section when omitted.",
    ),
    ArgSpec::optional(
        "parent",
        ArgKind::String,
        "The section group to add it to; the top level when omitted.",
    ),
    ArgSpec::optional(
        "notebook",
        ArgKind::String,
        "The notebook id; the notebook shown when omitted.",
    ),
];
const PAGE_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The page id; the page shown when omitted.",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "The section to move to; the page's own section when omitted.",
    ),
    ArgSpec::optional(
        "index",
        ArgKind::Integer,
        "Position among the section's pages; last when omitted.",
    ),
];
const PAGE_LEVEL_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The page id; the page shown when omitted.",
    ),
    ArgSpec::required(
        "level",
        ArgKind::Integer,
        "0 for a page, 1 or 2 for a subpage.",
    ),
];
const SECTION_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The section or group id; the section shown when omitted.",
    ),
    ArgSpec::optional(
        "parent",
        ArgKind::String,
        "The section group to move into; the top level when omitted.",
    ),
    ArgSpec::optional(
        "index",
        ArgKind::Integer,
        "Position among the children of the parent; last when omitted.",
    ),
];
const FONT_FAMILY_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "name",
    ArgKind::String,
    "Font family name.",
)];
const FONT_SIZE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "points",
    ArgKind::Number,
    "Font size in points.",
)];
const COLOR_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "color",
    ArgKind::String,
    "Color as #RRGGBB or #RRGGBBAA; the last used color when omitted.",
)];
const STYLE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "style",
    ArgKind::String,
    "Style name: heading1 to heading6, title, citation, quote, code, or normal.",
)];
const TAG_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "tag",
    ArgKind::String,
    "Tag id, for example todo, important, or question.",
)];
const TAG_ADD_ARGS: &[ArgSpec] = &[
    ArgSpec::required("name", ArgKind::String, "The tag name, 1 to 40 characters."),
    ArgSpec::optional(
        "icon",
        ArgKind::String,
        "Icon id, for example star or flag; dot when omitted.",
    ),
    ArgSpec::optional(
        "font_color",
        ArgKind::String,
        "Text color as #RRGGBB, or none.",
    ),
    ArgSpec::optional(
        "highlight",
        ArgKind::String,
        "Highlight color as #RRGGBB, or none.",
    ),
];
const TAG_EDIT_ARGS: &[ArgSpec] = &[
    ArgSpec::required("tag", ArgKind::String, "Id of the custom tag."),
    ArgSpec::optional("name", ArgKind::String, "The new name, 1 to 40 characters."),
    ArgSpec::optional("icon", ArgKind::String, "The new icon id."),
    ArgSpec::optional(
        "font_color",
        ArgKind::String,
        "Text color as #RRGGBB, or none.",
    ),
    ArgSpec::optional(
        "highlight",
        ArgKind::String,
        "Highlight color as #RRGGBB, or none.",
    ),
];
const TAG_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("tag", ArgKind::String, "Id of the tag."),
    ArgSpec::required("direction", ArgKind::String, "up or down."),
];
const TAG_NTH_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "number",
    ArgKind::Integer,
    "Position in the tag list, 1 to 9.",
)];
const TABLE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional("rows", ArgKind::Integer, "Number of rows."),
    ArgSpec::optional("columns", ArgKind::Integer, "Number of columns."),
];
const SPELLING_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "enabled",
    ArgKind::Bool,
    "True or false; the setting is flipped when omitted.",
)];
const SPELL_WORD_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "word",
    ArgKind::String,
    "The word, 1 to 40 letters.",
)];
const SPELL_REPLACE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("at", ArgKind::Integer, "Byte offset in the page text."),
    ArgSpec::required("replacement", ArgKind::String, "The word to put there."),
];
const TABLE_ALIGN_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "align",
    ArgKind::String,
    "left, center, right, or none.",
)];
const TEMPLATE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "template",
        ArgKind::String,
        "Template id; opens the template pane when omitted.",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "Section id for the new page; the section shown when omitted.",
    ),
];
const TEMPLATE_SAVE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "name",
    ArgKind::String,
    "Name of the template; a name already in use is refused.",
)];
const TEMPLATE_ID_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "template",
    ArgKind::String,
    "Template id: blank, lecture, meeting, todo, project, or user:<name>.",
)];
const TEMPLATE_DEFAULT_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "template",
        ArgKind::String,
        "Template id; none or blank removes the default.",
    ),
    ArgSpec::optional(
        "section",
        ArgKind::String,
        "Section id; the section shown when omitted.",
    ),
];
const VERSION_FILE_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "file",
    ArgKind::String,
    "Version file name from the list; the selected version when omitted.",
)];
const VERSION_SELECT_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "file",
    ArgKind::String,
    "Version file name from the list.",
)];
const TRASH_SLOT_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "slot",
    ArgKind::String,
    "Slot name of the deleted item from the Recycle Bin list.",
)];
const RECYCLE_EMPTY_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "confirm",
    ArgKind::Bool,
    "True to delete everything now; otherwise the pane asks first.",
)];
const EQUATION_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "latex",
        ArgKind::String,
        "The formula as LaTeX math, up to 4 KiB, with no unescaped dollar sign; the selection or a placeholder when omitted.",
    ),
    ArgSpec::optional(
        "display",
        ArgKind::Bool,
        "Insert a display formula ($$...$$) instead of an inline one ($...$).",
    ),
];
const SYMBOL_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "symbol",
    ArgKind::String,
    "The symbol to insert; opens the symbol picker when omitted.",
)];
const PEN_ARGS: &[ArgSpec] = &[
    ArgSpec::optional("color", ArgKind::String, "Color as #RRGGBB or #RRGGBBAA."),
    ArgSpec::optional("width", ArgKind::Number, "Stroke width in points."),
];
const PEN_TEXTURE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional("color", ArgKind::String, "Color as #RRGGBB or #RRGGBBAA."),
    ArgSpec::optional("width", ArgKind::Number, "Stroke width in points."),
    ArgSpec::optional(
        "texture",
        ArgKind::String,
        "plain, pencil, rainbow, galaxy, lava, ocean, gold, silver, bronze, or rose_gold.",
    ),
];
const TOOL_INDEX_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "index",
    ArgKind::Integer,
    "Position in the Draw tab's list of pens, counting from 0.",
)];
const TOOL_DELETE_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "index",
    ArgKind::Integer,
    "Position in the list, counting from 0; the tool in use when omitted.",
)];
const TOOL_ADD_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "kind",
        ArgKind::String,
        "pen or highlighter; pen when omitted.",
    ),
    ArgSpec::optional("color", ArgKind::String, "Color as #RRGGBB or #RRGGBBAA."),
    ArgSpec::optional("width", ArgKind::Number, "Stroke width in points."),
    ArgSpec::optional(
        "texture",
        ArgKind::String,
        "For a pen: pencil, rainbow, galaxy, lava, ocean, gold, silver, bronze, or rose_gold.",
    ),
];
const EYEDROPPER_ARGS: &[ArgSpec] = &[
    ArgSpec::required("x", ArgKind::Number, "Page x in page units."),
    ArgSpec::required("y", ArgKind::Number, "Page y in page units."),
    ArgSpec::optional(
        "radius",
        ArgKind::Number,
        "How far from a stroke's edge still counts, in page units.",
    ),
    ArgSpec::optional(
        "page_color",
        ArgKind::String,
        "Page text or background color under the point; used when no stroke is there.",
    ),
];
const ALWAYS_RULE_LINES_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "enabled",
        ArgKind::Bool,
        "True or false; the setting is flipped when omitted.",
    ),
    ArgSpec::optional(
        "style",
        ArgKind::String,
        "The rule style new pages start with (a view.rule_lines style); the style of the page shown, or narrow, when omitted.",
    ),
];
const ERASER_ARGS: &[ArgSpec] = &[
    ArgSpec::optional("mode", ArgKind::String, "stroke or point."),
    ArgSpec::optional(
        "size",
        ArgKind::String,
        "small, medium, or large; the size of the point eraser.",
    ),
];
const ERASE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "points",
        ArgKind::Array,
        "The path of the eraser's center in page units, each [x, y].",
    ),
    ArgSpec::required(
        "radius",
        ArgKind::Number,
        "The eraser's reach in page units.",
    ),
    ArgSpec::optional(
        "mode",
        ArgKind::String,
        "stroke or point; the eraser in use when omitted.",
    ),
    ArgSpec::optional(
        "join",
        ArgKind::Bool,
        "True to undo together with the erase before it, for the rest of one drag.",
    ),
];
const REQUIRED_COLOR_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "color",
    ArgKind::String,
    "Color as #RRGGBB or #RRGGBBAA, or none.",
)];
const PEN_WIDTH_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "width",
    ArgKind::Number,
    "Stroke width in points.",
)];
const STROKE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "points",
        ArgKind::Array,
        "The stroke's points in page units, each [x, y] or [x, y, pressure] with pressure 0 to 1.",
    ),
    ArgSpec::optional(
        "snap",
        ArgKind::Number,
        "How near the ruler's edge (page units) the stroke must start to be laid along it; used only while the ruler is shown (default 8).",
    ),
];
const SHAPE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "kind",
    ArgKind::String,
    "Shape preset: line, arrow, double_arrow, rectangle, rounded_rectangle, ellipse, triangle, right_triangle, diamond, pentagon, hexagon, parallelogram, trapezoid, star, cloud, or axes.",
)];
const SHAPE_ID_ARG: ArgSpec = ArgSpec::optional(
    "id",
    ArgKind::String,
    "The shape id; the selected shape when left out.",
);
const SHAPE_INSERT_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "x",
        ArgKind::Number,
        "Page x of the box's top-left corner (a line's start).",
    ),
    ArgSpec::required(
        "y",
        ArgKind::Number,
        "Page y of the box's top-left corner (a line's start).",
    ),
    ArgSpec::required(
        "w",
        ArgKind::Number,
        "Width of the box; negative for a line that runs left.",
    ),
    ArgSpec::required(
        "h",
        ArgKind::Number,
        "Height of the box; negative for a line that runs up.",
    ),
    ArgSpec::optional(
        "kind",
        ArgKind::String,
        "Shape preset; the one the shape tool has when left out.",
    ),
    ArgSpec::optional(
        "rot",
        ArgKind::Number,
        "Degrees clockwise about the center (default 0).",
    ),
    ArgSpec::optional(
        "stroke",
        ArgKind::String,
        "Outline color, #RRGGBB or #RRGGBBAA (default the pen color).",
    ),
    ArgSpec::optional(
        "width",
        ArgKind::Number,
        "Outline width in points (default the pen width).",
    ),
    ArgSpec::optional(
        "fill",
        ArgKind::String,
        "Fill color, or none (default none).",
    ),
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The id for the new shape (default the next free one).",
    ),
];
const SHAPE_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("dx", ArgKind::Number, "Page units to move right."),
    ArgSpec::required("dy", ArgKind::Number, "Page units to move down."),
    SHAPE_ID_ARG,
];
const SHAPE_RESIZE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "x",
        ArgKind::Number,
        "Page x of the box's top-left corner (a line's start).",
    ),
    ArgSpec::required(
        "y",
        ArgKind::Number,
        "Page y of the box's top-left corner (a line's start).",
    ),
    ArgSpec::required("w", ArgKind::Number, "Width of the box."),
    ArgSpec::required("h", ArgKind::Number, "Height of the box."),
    ArgSpec::optional(
        "rot",
        ArgKind::Number,
        "Degrees clockwise; unchanged when left out.",
    ),
    SHAPE_ID_ARG,
];
const SHAPE_ROTATE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("degrees", ArgKind::Number, "Degrees to turn clockwise."),
    SHAPE_ID_ARG,
];
const SHAPE_ONLY_ID_ARGS: &[ArgSpec] = &[SHAPE_ID_ARG];
const BOXES_ARG: ArgSpec = ArgSpec::optional(
    "boxes",
    ArgKind::Array,
    "Boxes of pictures, files, and containers from the layout, each { kind, id or src + nth, x, y, w, h }.",
);
const SELECT_REGION_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "polygon",
        ArgKind::Array,
        "A lasso loop: page points, each [x, y].",
    ),
    ArgSpec::optional(
        "rect",
        ArgKind::Array,
        "A rectangle: [x0, y0, x1, y1] in page units.",
    ),
    ArgSpec::optional(
        "add",
        ArgKind::Bool,
        "True to add to the selection instead of replacing it.",
    ),
    BOXES_ARG,
];
const SELECT_SET_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "items",
        ArgKind::Array,
        "Objects to select, each { kind: stroke, shape, container, picture, or file; id, or src and nth }.",
    ),
    ArgSpec::optional(
        "add",
        ArgKind::Bool,
        "True to add to the selection instead of replacing it.",
    ),
];
const SELECT_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required("dx", ArgKind::Number, "Page units to move right."),
    ArgSpec::required("dy", ArgKind::Number, "Page units to move down."),
    BOXES_ARG,
];
const SPACE_INSERT_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "at",
        ArgKind::Number,
        "Where the line is, as a page y (or x for the x axis).",
    ),
    ArgSpec::required(
        "amount",
        ArgKind::Number,
        "Page units to push content away; negative pulls it back.",
    ),
    ArgSpec::optional(
        "axis",
        ArgKind::String,
        "y (default): a horizontal line pushes content down; x: a vertical line pushes it right.",
    ),
    BOXES_ARG,
];
const ENABLED_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "enabled",
    ArgKind::Bool,
    "True or false; the setting is flipped when left out.",
)];
const SHAPE_STYLE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "stroke",
        ArgKind::String,
        "Outline color, #RRGGBB or #RRGGBBAA.",
    ),
    ArgSpec::optional("width", ArgKind::Number, "Outline width in points."),
    ArgSpec::optional("fill", ArgKind::String, "Fill color, or none."),
    SHAPE_ID_ARG,
];
const RULER_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "enabled",
        ArgKind::Bool,
        "Show or hide the ruler; toggled when left out.",
    ),
    ArgSpec::optional("x", ArgKind::Number, "Page x of the ruler's center."),
    ArgSpec::optional("y", ArgKind::Number, "Page y of the ruler's center."),
    ArgSpec::optional("angle", ArgKind::Number, "Degrees clockwise."),
    ArgSpec::optional("length", ArgKind::Number, "Length in page units."),
];
const INK_TO_SHAPE_MODE_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "enabled",
    ArgKind::Bool,
    "Turn Ink to Shape on or off; toggled when left out.",
)];
const TOUCH_MODE_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "enabled",
    ArgKind::Bool,
    "Turn Draw with Touch on or off; toggled when left out.",
)];
const INK_TO_SHAPE_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "id",
        ArgKind::String,
        "The stroke to convert; the topmost pen stroke of the page when left out.",
    ),
    ArgSpec::optional(
        "threshold",
        ArgKind::Number,
        "How sure the recognizer must be, 0 to 1 (default 0.6).",
    ),
];
const INK_REPLAY_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "enabled",
        ArgKind::Bool,
        "Start (true) or end (false) the replay; toggled when left out.",
    ),
    ArgSpec::optional(
        "speed",
        ArgKind::Number,
        "How fast to play, 0.25 to 8 (1 is normal; the bar offers 0.5, 1, 2, and 4).",
    ),
    ArgSpec::optional(
        "from",
        ArgKind::String,
        "The id of the stroke to start from (replay from this point).",
    ),
];
const REPLAY_PLAY_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "speed",
    ArgKind::Number,
    "How fast to play, 0.25 to 8 (1 is normal).",
)];
const REPLAY_SPEED_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "speed",
    ArgKind::Number,
    "How fast to play, 0.25 to 8 (1 is normal; the bar offers 0.5, 1, 2, and 4).",
)];
const REPLAY_SEEK_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "time",
    ArgKind::Number,
    "Seconds from the start of the replay.",
)];
const REPLAY_ADVANCE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "seconds",
    ArgKind::Number,
    "Seconds of time to let pass.",
)];
const LINK_FOLLOW_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "target",
        ArgKind::String,
        "The text of the link: a page name or a Section/Page path.",
    ),
    ArgSpec::optional(
        "create",
        ArgKind::Bool,
        "Create the page in the current section when none matches (default: true).",
    ),
];
const LINK_PICKER_CHOOSE_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "page",
    ArgKind::String,
    "The id of the page to link to; omitted uses the highlighted one.",
)];
const PAGE_COPY_LINK_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "id",
    ArgKind::String,
    "The id of the page to link to; omitted uses the page shown.",
)];
const LINK_OPEN_URL_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "url",
    ArgKind::String,
    "A notecraft://open?notebook=<id>&page=<id> link.",
)];
const NEW_WINDOW_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "page",
    ArgKind::String,
    "The id of the page the new window shows; omitted uses the page shown.",
)];
const WINDOW_CLOSE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "id",
    ArgKind::Integer,
    "The id of the window to close.",
)];
const QAT_COMMAND_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "command",
    ArgKind::String,
    "The id of the command.",
)];
const QAT_MOVE_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "command",
        ArgKind::String,
        "The id of the command or control on the toolbar.",
    ),
    ArgSpec::required(
        "to",
        ArgKind::Integer,
        "The new place, from 0; past the end means last.",
    ),
];
const QAT_POSITION_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "position",
    ArgKind::String,
    "above or below the ribbon.",
)];
const LINKS_UPDATE_ON_RENAME_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "enabled",
    ArgKind::Bool,
    "True or false; the setting is flipped when omitted.",
)];
const LINK_PICKER_MOVE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "delta",
    ArgKind::Integer,
    "How many entries to move: 1 is down, -1 is up.",
)];
const SEARCH_RUN_ARGS: &[ArgSpec] = &[
    ArgSpec::required("query", ArgKind::String, "The words to look for."),
    ArgSpec::optional(
        "scope",
        ArgKind::String,
        "page, section, group, notebook, or all (default: the last scope used).",
    ),
    ArgSpec::optional(
        "sort",
        ArgKind::String,
        "relevance, section, title, or modified (default: the last sort used).",
    ),
];
const TAG_FIND_ARGS: &[ArgSpec] = &[
    ArgSpec::optional(
        "scope",
        ArgKind::String,
        "page, section, group, notebook, or all (default: the last scope used).",
    ),
    ArgSpec::optional(
        "group",
        ArgKind::String,
        "tag, section, title, or date (default: the last grouping used).",
    ),
    ArgSpec::optional(
        "only_unchecked",
        ArgKind::Bool,
        "True to hide checked To Do items.",
    ),
];
const TAG_SUMMARY_GROUP_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "group",
    ArgKind::String,
    "tag, section, title, or date.",
)];
const TAG_SUMMARY_UNCHECKED_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "value",
    ArgKind::Bool,
    "True to show only unchecked items.",
)];
const TAG_SUMMARY_ITEM_ARGS: &[ArgSpec] = &[
    ArgSpec::required("page", ArgKind::String, "The id of the page."),
    ArgSpec::required(
        "at",
        ArgKind::Integer,
        "Byte offset of the paragraph in the page text.",
    ),
    ArgSpec::optional(
        "tag",
        ArgKind::String,
        "The tag id, to find the paragraph again.",
    ),
    ArgSpec::optional(
        "text",
        ArgKind::String,
        "The paragraph text, to find the paragraph again.",
    ),
];
const SEARCH_SCOPE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "scope",
    ArgKind::String,
    "page, section, group, notebook, or all.",
)];
const SEARCH_SORT_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "sort",
    ArgKind::String,
    "relevance, section, title, or modified.",
)];
const CONVERT_ARGS: &[ArgSpec] = &[ArgSpec::optional(
    "confirm",
    ArgKind::Bool,
    "True to convert; without it the command only returns the warning to show first.",
)];
const RULE_LINE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "style",
    ArgKind::String,
    "none, narrow, college, standard, wide, grid_small, grid_medium, grid_large, or grid_xlarge.",
)];
const PAPER_SIZE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "size",
    ArgKind::String,
    "auto, letter, legal, a4, or a5.",
)];
const ZOOM_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "percent",
    ArgKind::Integer,
    "Zoom level, 10 to 400.",
)];
const THEME_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "preset",
    ArgKind::String,
    "onenote2016, onenote2019, onenote2021, or m365.",
)];
const MODE_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "mode",
    ArgKind::String,
    "light, dark, or system.",
)];
const RIBBON_LAYOUT_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "layout",
    ArgKind::String,
    "classic or simplified.",
)];
const RIBBON_SHOW_ARGS: &[ArgSpec] = &[ArgSpec::required(
    "mode",
    ArgKind::String,
    "always, tabs, or full_screen.",
)];

/// Every built-in command, in ribbon order.
pub(super) static SPECS: &[CommandSpec] = &[
    // File tab (backstage view)
    CommandSpec::new(
        ids::FILE_NEW_NOTEBOOK,
        "New Notebook",
        "Create a notebook in a folder you choose.",
    )
    .args(NOTEBOOK_PATH_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_OPEN_NOTEBOOK,
        "Open Notebook",
        "Open a notebook folder.",
    )
    .args(NOTEBOOK_PATH_ARGS)
    .shortcut("Ctrl+O")
    .ready(),
    CommandSpec::new(
        ids::FILE_OPEN,
        "Open File",
        "Open a .md or .notecraft page file.",
    )
    .args(FILE_PATH_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_RECENT_CLEAR,
        "Clear Recent",
        "Remove every notebook and page from the recent list.",
    )
    .ready(),
    CommandSpec::new(
        ids::FILE_RECENT_REMOVE,
        "Remove from Recent",
        "Remove one notebook or page from the recent list.",
    )
    .args(RECENT_REMOVE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_INFO,
        "Info",
        "Show the open notebooks and where they are stored.",
    ),
    CommandSpec::new(
        ids::FILE_NOTEBOOK_PROPERTIES,
        "Notebook Properties",
        "Show a notebook's name, color, folder, and storage format. The app opens the Notebook Properties dialog, where the name and color can be changed and the storage format switched.",
    )
    .args(NOTEBOOK_ID_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_NOTEBOOK_OPEN_FOLDER,
        "Open Notebook Folder",
        "Show the notebook's folder in the file manager. The app opens the folder; the command reports its path.",
    )
    .args(NOTEBOOK_ID_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_CLOSE_NOTEBOOK,
        "Close Notebook",
        "Close the current notebook. Its folder and files stay where they are.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::FILE_PRINT,
        "Print",
        "Print the page or pages shown. The app opens the print dialog when no printer or path is given.",
    )
    .args(PRINT_ARGS)
    .shortcut("Ctrl+P")
    .ready(),
    CommandSpec::new(
        ids::FILE_PRINT_PREVIEW,
        "Print Preview",
        "Preview pages before printing them. The app opens the print dialog; with arguments this reports the pages and sheets a print would take.",
    )
    .args(PRINT_PREVIEW_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT,
        "Export",
        "Export a page, section, or notebook to PDF, HTML, or a zip file.",
    ),
    CommandSpec::new(
        ids::FILE_EXPORT_PDF,
        "Export to PDF",
        "Save the page or section shown as a PDF file.",
    )
    .args(EXPORT_PDF_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT_HTML,
        "Export to HTML",
        "Save the page or section shown as one self-contained HTML file.",
    )
    .args(EXPORT_HTML_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT_ZIP,
        "Export Notebook as Zip",
        "Save the notebook folder as a zip file, without its search index.",
    )
    .args(EXPORT_ZIP_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_IMPORT_ONENOTE,
        "Import OneNote File",
        "Convert a OneNote file (.one, .onetoc2, or .onepkg) into a new notebook, with a report page of anything left out.",
    )
    .args(IMPORT_ONENOTE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT_ONENOTE_SECTION,
        "Export Section as OneNote Section",
        "Save the section shown as a OneNote section file (.one), with a report of what OneNote's format could not express.",
    )
    .args(EXPORT_ONENOTE_SECTION_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT_ONENOTE_PACKAGE,
        "Export Notebook as OneNote Package",
        "Save the notebook as a OneNote package (.onepkg), with a report of what OneNote's format could not express.",
    )
    .args(EXPORT_ONENOTE_PACKAGE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT_ONENOTE_NOTEBOOK,
        "Export Notebook as OneNote Folder",
        "Save the notebook as a folder of OneNote files (.onetoc2 and .one) that OneNote can open.",
    )
    .args(EXPORT_ONENOTE_NOTEBOOK_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_EXPORT_MARKDOWN,
        "Export to Markdown",
        "Save the page, section, or notebook shown as Markdown, with a report of what Markdown has no form for. The notebook stays as it is.",
    )
    .args(EXPORT_MARKDOWN_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_SAVE_AS_MARKDOWN,
        "Save As Markdown",
        "Write the notebook as a Markdown notebook folder and open it in place of this one. The original notebook is kept.",
    )
    .args(SAVE_AS_MARKDOWN_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_SAVE_AS,
        "Save As",
        "Save a copy of the notebook or section as a Markdown folder or in OneNote format. The notebook shown stays as it is.",
    )
    .args(SAVE_AS_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FILE_SYNC_ONENOTE,
        "Save to OneNote Format Now",
        "Write the unsaved pages of a notebook stored in OneNote format to its files without waiting for the timer.",
    )
    .ready(),
    CommandSpec::new(
        ids::NOTEBOOK_CONVERT,
        "Convert Notebook Format",
        "Switch the notebook between the Markdown folder and OneNote format, with a backup and a conversion report.",
    )
    .args(NOTEBOOK_CONVERT_ARGS)
    .ready(),
    CommandSpec::new(
        ids::NOTEBOOK_FORMAT,
        "Notebook Format",
        "Report how the notebook shown is stored: Markdown folder or OneNote format.",
    )
    .ready(),
    CommandSpec::new(
        ids::NOTEBOOK_ONENOTE_CONFIRM_SAVE,
        "Save in OneNote Format Anyway",
        "Save a page in OneNote format although the format cannot keep everything on it.",
    )
    .args(PAGE_ARG_ONLY)
    .ready(),
    CommandSpec::new(
        ids::NOTEBOOK_ONENOTE_CANCEL_SAVE,
        "Keep Editing",
        "Do not save a page in OneNote format yet.",
    )
    .args(PAGE_ARG_ONLY)
    .ready(),
    CommandSpec::new(ids::FILE_OPTIONS, "Options", "Open the NoteCraft settings."),
    CommandSpec::new(
        ids::FILE_ABOUT,
        "About NoteCraft",
        "Show the version, build, and licenses.",
    )
    .ready(),
    CommandSpec::new(
        ids::FILE_COPY_ABOUT_INFO,
        "Copy About Info",
        "Copy the version, build, and system details to the clipboard for a bug report.",
    )
    .ready(),
    CommandSpec::new(
        ids::FILE_RESTORE_UNSAVED,
        "Restore Unsaved Changes",
        "Put back the unsaved text found from the last session.",
    )
    .ready(),
    CommandSpec::new(
        ids::FILE_DISCARD_UNSAVED,
        "Discard Unsaved Changes",
        "Throw away the unsaved text found from the last session.",
    )
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::FILE_KEEP_MY_VERSION,
        "Keep My Version",
        "Keep the text on the page when the file also changed outside NoteCraft.",
    )
    .ready(),
    CommandSpec::new(
        ids::FILE_USE_OUTSIDE_VERSION,
        "Use Outside Version",
        "Replace the text on the page with the version changed outside NoteCraft.",
    )
    .destructive()
    .ready(),
    // Home tab: Clipboard group
    CommandSpec::new(ids::EDIT_CUT, "Cut", "Move the selection to the clipboard.")
        .undoable()
        .shortcut("Ctrl+X")
        .ready(),
    CommandSpec::new(
        ids::EDIT_COPY,
        "Copy",
        "Copy the selection to the clipboard.",
    )
    .shortcut("Ctrl+C")
    .ready(),
    CommandSpec::new(ids::EDIT_PASTE, "Paste", "Paste from the clipboard.")
        .args(PASTE_ARGS)
        .undoable()
        .shortcut("Ctrl+V")
        .ready(),
    CommandSpec::new(
        ids::EDIT_PASTE_KEEP_FORMATTING,
        "Keep Source Formatting",
        "Paste and keep the formatting of the copied content.",
    )
    .undoable(),
    CommandSpec::new(
        ids::EDIT_PASTE_MERGE_FORMATTING,
        "Merge Formatting",
        "Paste and match the formatting around the cursor.",
    )
    .undoable(),
    CommandSpec::new(
        ids::EDIT_PASTE_TEXT_ONLY,
        "Keep Text Only",
        "Paste plain text without formatting.",
    )
    .args(PASTE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::EDIT_PASTE_PICTURE,
        "Paste as Picture",
        "Paste the clipboard content as a picture.",
    )
    .args(PASTE_PICTURE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::EDIT_FORMAT_PAINTER,
        "Format Painter",
        "Copy formatting from the selection and apply it to the next text you select.",
    )
    .shortcut("Ctrl+Shift+C"),
    // Editing commands shared by the Quick Access Toolbar, the Draw tab, and shortcuts
    CommandSpec::new(ids::EDIT_UNDO, "Undo", "Undo the last change.")
        .shortcut("Ctrl+Z")
        .ready(),
    CommandSpec::new(ids::EDIT_REDO, "Redo", "Redo the last undone change.")
        .shortcut("Ctrl+Y")
        .ready(),
    CommandSpec::new(
        ids::EDIT_SELECT_ALL,
        "Select All",
        "Select everything in the current container, then on the page.",
    )
    .shortcut("Ctrl+A")
    .ready(),
    CommandSpec::new(ids::EDIT_DELETE, "Delete", "Delete the selection.")
        .undoable()
        .destructive()
        .shortcut("Delete")
        .ready(),
    CommandSpec::new(
        ids::EDIT_FIND,
        "Find on Page",
        "Find text on the current page.",
    )
    .args(FIND_ARGS)
    .shortcut("Ctrl+F")
    .ready(),
    CommandSpec::new(
        ids::EDIT_FIND_SET_QUERY,
        "Find Text",
        "Change the text to find on the current page.",
    )
    .args(FIND_QUERY_ARGS)
    .ready(),
    CommandSpec::new(
        ids::EDIT_FIND_NEXT,
        "Find Next",
        "Go to the next match on the current page.",
    )
    .shortcut("F3")
    .ready(),
    CommandSpec::new(
        ids::EDIT_FIND_PREVIOUS,
        "Find Previous",
        "Go to the previous match on the current page.",
    )
    .shortcut("Shift+F3")
    .ready(),
    CommandSpec::new(ids::EDIT_FIND_CLOSE, "Close Find", "Close the find bar.").ready(),
    // Home tab: Basic Text group
    CommandSpec::new(
        ids::FORMAT_FONT_FAMILY,
        "Font",
        "Set the font family of the selection.",
    )
    .undoable()
    .args(FONT_FAMILY_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FORMAT_FONT_SIZE,
        "Font Size",
        "Set the font size of the selection.",
    )
    .undoable()
    .args(FONT_SIZE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FORMAT_BULLETS,
        "Bullets",
        "Start or remove a bulleted list.",
    )
    .undoable()
    .shortcut("Ctrl+.")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_NUMBERING,
        "Numbering",
        "Start or remove a numbered list.",
    )
    .undoable()
    .shortcut("Ctrl+/")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_OUTDENT,
        "Decrease Indent",
        "Move the paragraph one level left.",
    )
    .undoable()
    .shortcut("Alt+Shift+Left")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_INDENT,
        "Increase Indent",
        "Move the paragraph one level right.",
    )
    .undoable()
    .shortcut("Alt+Shift+Right")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_CLEAR,
        "Clear All Formatting",
        "Remove all formatting from the selection.",
    )
    .undoable()
    .shortcut("Ctrl+Shift+N")
    .ready(),
    CommandSpec::new(ids::FORMAT_BOLD, "Bold", "Make the selection bold.")
        .undoable()
        .shortcut("Ctrl+B")
        .ready(),
    CommandSpec::new(ids::FORMAT_ITALIC, "Italic", "Make the selection italic.")
        .undoable()
        .shortcut("Ctrl+I")
        .ready(),
    CommandSpec::new(
        ids::FORMAT_UNDERLINE,
        "Underline",
        "Underline the selection.",
    )
    .undoable()
    .shortcut("Ctrl+U")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_STRIKETHROUGH,
        "Strikethrough",
        "Draw a line through the selection.",
    )
    .undoable()
    .shortcut("Ctrl+-")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_SUBSCRIPT,
        "Subscript",
        "Make the selection subscript.",
    )
    .undoable()
    .shortcut("Ctrl+=")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_SUPERSCRIPT,
        "Superscript",
        "Make the selection superscript.",
    )
    .undoable()
    .shortcut("Ctrl+Shift+=")
    .ready(),
    CommandSpec::new(
        ids::FORMAT_HIGHLIGHT,
        "Text Highlight Color",
        "Highlight the selection with a color.",
    )
    .undoable()
    .shortcut("Ctrl+Alt+H")
    .args(COLOR_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FORMAT_FONT_COLOR,
        "Font Color",
        "Set the text color of the selection.",
    )
    .undoable()
    .args(COLOR_ARGS)
    .ready(),
    CommandSpec::new(
        ids::FORMAT_ALIGN_LEFT,
        "Align Left",
        "Align the paragraph to the left.",
    )
    .undoable()
    .shortcut("Ctrl+L")
    .ready(),
    CommandSpec::new(ids::FORMAT_ALIGN_CENTER, "Center", "Center the paragraph.")
        .undoable()
        .ready(),
    CommandSpec::new(
        ids::FORMAT_ALIGN_RIGHT,
        "Align Right",
        "Align the paragraph to the right.",
    )
    .undoable()
    .shortcut("Ctrl+R")
    .ready(),
    // Home tab: Styles group
    CommandSpec::new(
        ids::STYLE_APPLY,
        "Styles",
        "Apply a heading or paragraph style to the selection.",
    )
    .undoable()
    .args(STYLE_ARGS)
    .ready(),
    // Home tab: Tags group
    CommandSpec::new(
        ids::TAG_APPLY,
        "Tags",
        "Apply a note tag to the selected paragraph.",
    )
    .undoable()
    .args(TAG_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_TODO,
        "To Do Tag",
        "Add or check a To Do checkbox on the selected paragraph.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TAG_REMOVE,
        "Remove Tag",
        "Remove all note tags from the selected paragraph.",
    )
    .undoable()
    .shortcut("Ctrl+0")
    .ready(),
    CommandSpec::new(
        ids::TAG_FIND,
        "Find Tags",
        "List every tagged note in the Tags Summary pane.",
    )
    .args(TAG_FIND_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_SET_SCOPE,
        "Tags Summary Scope",
        "Choose where the Tags Summary looks.",
    )
    .args(SEARCH_SCOPE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_SET_GROUP,
        "Group Tags By",
        "Choose how the Tags Summary groups its items.",
    )
    .args(TAG_SUMMARY_GROUP_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_SET_UNCHECKED,
        "Show Only Unchecked Items",
        "Hide checked To Do items in the Tags Summary.",
    )
    .args(TAG_SUMMARY_UNCHECKED_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_REFRESH,
        "Refresh Results",
        "Read the tags again and refresh the Tags Summary.",
    )
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_OPEN_ITEM,
        "Go to Tagged Item",
        "Show the page of a tagged item with the caret at its paragraph.",
    )
    .args(TAG_SUMMARY_ITEM_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_CREATE_PAGE,
        "Create Summary Page",
        "Write a Tags Summary page in the current section.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TAG_SUMMARY_CLOSE,
        "Close Tags Summary",
        "Hide the Tags Summary pane.",
    )
    .ready(),
    CommandSpec::new(
        ids::TAG_CUSTOMIZE,
        "Customize Tags",
        "Add, change, or reorder the note tags in the gallery.",
    )
    .ready(),
    CommandSpec::new(
        ids::TAG_CUSTOM_ADD,
        "Add Tag",
        "Add a custom note tag to the gallery.",
    )
    .args(TAG_ADD_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_CUSTOM_EDIT,
        "Modify Tag",
        "Rename a custom note tag or change its icon or colors.",
    )
    .args(TAG_EDIT_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_CUSTOM_DELETE,
        "Delete Tag",
        "Remove a custom note tag from the gallery.",
    )
    .args(TAG_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::TAG_EDIT,
        "Modify Tag",
        "Change the name, icon, or colors of any note tag, a default one included.",
    )
    .args(TAG_EDIT_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_HIDE,
        "Delete Tag from List",
        "Take a default note tag out of the gallery. Text already tagged keeps its icon.",
    )
    .args(TAG_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::TAG_MOVE,
        "Move Tag",
        "Move a note tag up or down the gallery list, which sets Ctrl+1 to Ctrl+9.",
    )
    .args(TAG_MOVE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_RESET,
        "Reset Tag",
        "Give a default note tag its built-in name, icon, and colors back.",
    )
    .args(TAG_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TAG_RESET_ALL,
        "Reset Tags",
        "Put the built-in tag list back: hidden tags return, defaults look as built.",
    )
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::TAG_APPLY_NTH,
        "Apply Numbered Tag",
        "Apply the note tag at a position of the gallery list (Ctrl+1 to Ctrl+9).",
    )
    .undoable()
    .args(TAG_NTH_ARGS)
    .ready(),
    // Home tab: Email and Meetings groups
    CommandSpec::new(
        ids::EMAIL_PAGE,
        "Email Page",
        "Send the current page as an email.",
    )
    .shortcut("Ctrl+Shift+E"),
    CommandSpec::new(
        ids::MEETING_DETAILS,
        "Meeting Details",
        "Insert the details of a meeting on the page.",
    )
    .undoable(),
    // Insert tab
    CommandSpec::new(
        ids::INSERT_SPACE,
        "Insert Space",
        "Pick up the Insert Space tool: drag a line on the page to push content below or right of it away, or pull it back.",
    )
    .ready(),
    CommandSpec::new(ids::INSERT_TABLE, "Table", "Insert a table.")
        .undoable()
        .args(TABLE_ARGS)
        .ready(),
    CommandSpec::new(
        ids::INSERT_FILE_ATTACHMENT,
        "File Attachment",
        "Attach a file to the page as an icon.",
    )
    .args(INSERT_PATH_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::INSERT_FILE_PRINTOUT,
        "File Printout",
        "Attach a PDF and insert its pages as pictures.",
    )
    .args(INSERT_PATH_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::INSERT_PICTURE,
        "Pictures",
        "Insert a picture from a file.",
    )
    .args(INSERT_PATH_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PICTURE_RESIZE,
        "Resize Picture",
        "Set the display width of a picture; the height follows its proportions.",
    )
    .args(PICTURE_RESIZE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PICTURE_MOVE,
        "Move Picture",
        "Put a picture where you drag it on the page.",
    )
    .args(OBJECT_MOVE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::ATTACHMENT_MOVE,
        "Move File",
        "Put a file attachment where you drag it on the page.",
    )
    .args(OBJECT_MOVE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::ATTACHMENT_OPEN,
        "Open Attachment",
        "Open an attached file in its default app.",
    )
    .args(ATTACHMENT_SRC_ARGS)
    .ready(),
    CommandSpec::new(
        ids::INSERT_SCREEN_CLIPPING,
        "Screen Clipping",
        "Capture part of the screen and insert it as a picture.",
    )
    .undoable(),
    CommandSpec::new(
        ids::INSERT_LINK,
        "Link",
        "Insert a link to a web page, file, or another page.",
    )
    .undoable()
    .shortcut("Ctrl+K"),
    CommandSpec::new(
        ids::INSERT_AUDIO,
        "Record Audio",
        "Record audio and insert it on the page.",
    )
    .undoable(),
    CommandSpec::new(
        ids::INSERT_VIDEO,
        "Record Video",
        "Record video and insert it on the page.",
    )
    .undoable(),
    CommandSpec::new(ids::INSERT_DATE, "Date", "Insert the current date.")
        .undoable()
        .shortcut("Alt+Shift+D")
        .ready(),
    CommandSpec::new(ids::INSERT_TIME, "Time", "Insert the current time.")
        .undoable()
        .shortcut("Alt+Shift+T")
        .ready(),
    CommandSpec::new(
        ids::INSERT_DATE_TIME,
        "Date & Time",
        "Insert the current date and time.",
    )
    .undoable()
    .shortcut("Alt+Shift+F")
    .ready(),
    CommandSpec::new(
        ids::INSERT_PAGE_TEMPLATE,
        "Page Templates",
        "Create a page from a template.",
    )
    .undoable()
    .args(TEMPLATE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::INSERT_PAGE_TEMPLATE_SAVE,
        "Save Current Page as a Template",
        "Keep the text of the current page as a template of your own.",
    )
    .args(TEMPLATE_SAVE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::INSERT_PAGE_TEMPLATE_DELETE,
        "Delete Template",
        "Delete a template of your own.",
    )
    .args(TEMPLATE_ID_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::INSERT_PAGE_TEMPLATE_DEFAULT,
        "Default Template for New Pages",
        "Choose the template new pages in the current section start from.",
    )
    .args(TEMPLATE_DEFAULT_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::INSERT_PAGE_TEMPLATE_CLOSE,
        "Close Page Templates",
        "Close the Page Templates pane.",
    )
    .ready(),
    CommandSpec::new(ids::INSERT_EQUATION, "Equation", "Insert an equation.")
        .args(EQUATION_ARGS)
        .undoable()
        .shortcut("Alt+=")
        .ready(),
    // Table tab (contextual, PR 3.4)
    CommandSpec::new(
        ids::TABLE_INSERT_ABOVE,
        "Insert Above",
        "Insert a row above the selected cells.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TABLE_INSERT_BELOW,
        "Insert Below",
        "Insert a row below the selected cells.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TABLE_INSERT_LEFT,
        "Insert Left",
        "Insert a column to the left of the selected cells.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TABLE_INSERT_RIGHT,
        "Insert Right",
        "Insert a column to the right of the selected cells.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TABLE_DELETE_ROWS,
        "Delete Rows",
        "Delete the rows of the selected cells.",
    )
    .undoable()
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::TABLE_DELETE_COLUMNS,
        "Delete Columns",
        "Delete the columns of the selected cells.",
    )
    .undoable()
    .destructive()
    .ready(),
    CommandSpec::new(ids::TABLE_DELETE, "Delete Table", "Delete the table.")
        .undoable()
        .destructive()
        .ready(),
    CommandSpec::new(
        ids::TABLE_SELECT_CELL,
        "Select Cell",
        "Select the text of the cell the caret is in.",
    )
    .ready(),
    CommandSpec::new(
        ids::TABLE_SELECT_ROW,
        "Select Row",
        "Select the row the caret is in.",
    )
    .ready(),
    CommandSpec::new(
        ids::TABLE_SELECT_COLUMN,
        "Select Column",
        "Select the column the caret is in.",
    )
    .ready(),
    CommandSpec::new(ids::TABLE_SELECT, "Select Table", "Select the whole table.").ready(),
    CommandSpec::new(
        ids::TABLE_HEADER_ROW,
        "Header Row",
        "Turn the header row of the table on or off.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TABLE_ALIGN,
        "Align",
        "Align the text of the selected columns.",
    )
    .args(TABLE_ALIGN_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(ids::INSERT_SYMBOL, "Symbol", "Insert a symbol.")
        .undoable()
        .args(SYMBOL_ARGS),
    // Draw tab
    CommandSpec::new(
        ids::DRAW_TYPE,
        "Type",
        "Switch to typing and selecting text.",
    )
    .ready(),
    CommandSpec::new(
        ids::DRAW_LASSO,
        "Lasso Select",
        "Select ink and objects by drawing around them.",
    )
    .ready(),
    CommandSpec::new(
        ids::DRAW_PAN,
        "Panning Hand",
        "Move around the page by dragging.",
    ),
    CommandSpec::new(
        ids::DRAW_TOUCH,
        "Draw with Touch",
        "Let one finger draw with the current tool instead of panning the page.",
    )
    .args(TOUCH_MODE_ARGS)
    .ready(),
    CommandSpec::new(ids::DRAW_PEN, "Pen", "Draw with a pen.")
        .args(PEN_TEXTURE_ARGS)
        .ready(),
    CommandSpec::new(
        ids::DRAW_HIGHLIGHTER,
        "Highlighter",
        "Draw with a highlighter.",
    )
    .args(PEN_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DRAW_ERASER,
        "Eraser",
        "Erase ink strokes or parts of strokes.",
    )
    .args(ERASER_ARGS)
    .ready(),
    CommandSpec::new(
        ids::INK_ERASE,
        "Erase Ink",
        "Erase ink along a path: whole strokes or only the part under the eraser.",
    )
    .args(ERASE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_TOOL_SELECT,
        "Pick Up Tool",
        "Pick up a pen or highlighter from the Draw tab's list.",
    )
    .args(TOOL_INDEX_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DRAW_TOOL_ADD,
        "Add Pen",
        "Add a pen or highlighter to the Draw tab's list and pick it up.",
    )
    .args(TOOL_ADD_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DRAW_TOOL_DELETE,
        "Delete Tool",
        "Remove a pen or highlighter from the Draw tab's list.",
    )
    .args(TOOL_DELETE_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::DRAW_EYEDROPPER,
        "Eyedropper",
        "Take the color of the ink at a point on the page for the current pen.",
    )
    .args(EYEDROPPER_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DRAW_ALWAYS_RULE_LINES,
        "Always Create Pages with Rule Lines",
        "Start every new page with rule lines, as set here or in the Rule Lines menu.",
    )
    .args(ALWAYS_RULE_LINES_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DRAW_INK_REPLAY,
        "Ink Replay",
        "Play back how the ink on the page was drawn.",
    )
    .args(INK_REPLAY_ARGS)
    .ready(),
    CommandSpec::new(ids::REPLAY_PLAY, "Play", "Play the ink replay.")
        .args(REPLAY_PLAY_ARGS)
        .ready(),
    CommandSpec::new(
        ids::REPLAY_SPEED,
        "Replay Speed",
        "Set how fast the ink replay plays.",
    )
    .args(REPLAY_SPEED_ARGS)
    .ready(),
    CommandSpec::new(ids::REPLAY_PAUSE, "Pause", "Pause the ink replay.").ready(),
    CommandSpec::new(
        ids::REPLAY_REWIND,
        "Rewind",
        "Go back to the start of the ink replay.",
    )
    .ready(),
    CommandSpec::new(
        ids::REPLAY_SKIP_BACK,
        "Skip Back",
        "Go back to the start of the stroke being drawn, or the one before it.",
    )
    .ready(),
    CommandSpec::new(
        ids::REPLAY_SKIP_FORWARD,
        "Skip Forward",
        "Go forward to the start of the next stroke.",
    )
    .ready(),
    CommandSpec::new(
        ids::REPLAY_SEEK,
        "Seek Replay",
        "Go to a time in the ink replay.",
    )
    .args(REPLAY_SEEK_ARGS)
    .ready(),
    CommandSpec::new(
        ids::REPLAY_ADVANCE,
        "Advance Replay",
        "Let time pass in the ink replay.",
    )
    .args(REPLAY_ADVANCE_ARGS)
    .ready(),
    CommandSpec::new(ids::REPLAY_CLOSE, "Close Replay", "End the ink replay.").ready(),
    CommandSpec::new(
        ids::DRAW_COLOR,
        "Color",
        "Set the color of the current pen or highlighter.",
    )
    .args(REQUIRED_COLOR_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DRAW_THICKNESS,
        "Thickness",
        "Set the width of the current pen.",
    )
    .args(PEN_WIDTH_ARGS)
    .ready(),
    CommandSpec::new(
        ids::INK_ADD_STROKE,
        "Add Stroke",
        "Add a stroke drawn with the current pen to the page.",
    )
    .args(STROKE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TEXT_SET_CARET,
        "Place Caret",
        "Put the text caret at a position in the page text, or extend the selection to it.",
    )
    .args(SET_CARET_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TEXT_CLEAR_CARET,
        "Clear Caret",
        "Drop the text caret and selection, removing the container left if it is empty.",
    )
    .ready(),
    CommandSpec::new(
        ids::TEXT_MOVE,
        "Move Caret",
        "Move the text caret by a character, word, or line, or extend the selection.",
    )
    .args(MOVE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::TEXT_INSERT,
        "Type Text",
        "Type text at the caret, replacing the selection.",
    )
    .args(INSERT_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::TEXT_DELETE,
        "Delete Text",
        "Delete backward or forward by a character or a word.",
    )
    .args(DELETE_ARGS)
    .undoable()
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::TEXT_ENTER,
        "Enter",
        "Start a new paragraph or list item, or a line break.",
    )
    .args(ENTER_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(ids::TEXT_TAB, "Tab", "Move list items in or out a level.")
        .args(TAB_ARGS)
        .undoable()
        .ready(),
    CommandSpec::new(
        ids::CONTAINER_NEW,
        "New Container",
        "Start a new note container at a point on the page.",
    )
    .args(POINT_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::CONTAINER_MOVE,
        "Move Container",
        "Move a note container to a point on the page.",
    )
    .args(CONTAINER_MOVE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::CONTAINER_RESIZE,
        "Resize Container",
        "Change the width of a note container.",
    )
    .args(CONTAINER_RESIZE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_RULER,
        "Ruler",
        "Show or hide the ruler for drawing straight lines.",
    )
    .args(RULER_ARGS)
    .ready(),
    CommandSpec::new(ids::DRAW_SHAPE, "Shapes", "Draw a shape.")
        .args(SHAPE_ARGS)
        .ready(),
    CommandSpec::new(
        ids::SHAPE_INSERT,
        "Add Shape",
        "Add a shape to the page in a box you give.",
    )
    .args(SHAPE_INSERT_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(ids::SHAPE_MOVE, "Move Shape", "Move a shape on the page.")
        .args(SHAPE_MOVE_ARGS)
        .undoable()
        .ready(),
    CommandSpec::new(
        ids::SHAPE_RESIZE,
        "Resize Shape",
        "Give a shape a new size and place.",
    )
    .args(SHAPE_RESIZE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(ids::SHAPE_ROTATE, "Rotate Shape", "Turn a shape.")
        .args(SHAPE_ROTATE_ARGS)
        .undoable()
        .ready(),
    CommandSpec::new(ids::SHAPE_DELETE, "Delete Shape", "Remove a shape from the page.")
        .args(SHAPE_ONLY_ID_ARGS)
        .undoable()
        .ready(),
    CommandSpec::new(
        ids::SHAPE_SET_STYLE,
        "Format Shape",
        "Change the outline color, outline width, or fill of a shape; with no shape selected, of the next shapes drawn.",
    )
    .args(SHAPE_STYLE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(ids::SHAPE_SELECT, "Select Shape", "Select a shape on the page.")
        .args(SHAPE_ONLY_ID_ARGS)
        .ready(),
    CommandSpec::new(
        ids::SELECT_REGION,
        "Select Region",
        "Select the objects inside a lasso loop or a rectangle.",
    )
    .args(SELECT_REGION_ARGS)
    .ready(),
    CommandSpec::new(ids::SELECT_SET, "Select Objects", "Select the named objects.")
        .args(SELECT_SET_ARGS)
        .ready(),
    CommandSpec::new(ids::SELECT_CLEAR, "Select Nothing", "Clear the selection.").ready(),
    CommandSpec::new(
        ids::SELECT_MOVE,
        "Move Selection",
        "Move the selected objects.",
    )
    .args(SELECT_MOVE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::SELECT_DELETE,
        "Delete Selection",
        "Delete the selected objects.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::SPACE_INSERT,
        "Insert Space Here",
        "Push content beyond a line away, or pull it back.",
    )
    .args(SPACE_INSERT_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_BRING_TO_FRONT,
        "Bring to Front",
        "Move the selection in front of all other objects.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_BRING_FORWARD,
        "Bring Forward",
        "Move the selection one step forward.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_SEND_BACKWARD,
        "Send Backward",
        "Move the selection one step back.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_SEND_TO_BACK,
        "Send to Back",
        "Move the selection behind all other objects.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_ROTATE_RIGHT,
        "Rotate Right 90",
        "Rotate the selection 90 degrees clockwise.",
    )
    .undoable(),
    CommandSpec::new(
        ids::DRAW_ROTATE_LEFT,
        "Rotate Left 90",
        "Rotate the selection 90 degrees counterclockwise.",
    )
    .undoable(),
    CommandSpec::new(
        ids::DRAW_FLIP_HORIZONTAL,
        "Flip Horizontal",
        "Flip the selection left to right.",
    )
    .undoable(),
    CommandSpec::new(
        ids::DRAW_FLIP_VERTICAL,
        "Flip Vertical",
        "Flip the selection top to bottom.",
    )
    .undoable(),
    CommandSpec::new(
        ids::DRAW_INK_TO_SHAPE,
        "Ink to Shape",
        "Turn new drawings into clean shapes.",
    )
    .args(INK_TO_SHAPE_MODE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::INK_TO_SHAPE,
        "Convert Stroke to Shape",
        "Turn a pen stroke into the shape it looks like.",
    )
    .args(INK_TO_SHAPE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::DRAW_INK_TO_TEXT,
        "Ink to Text",
        "Convert the selected handwriting to typed text.",
    )
    .undoable(),
    CommandSpec::new(
        ids::DRAW_INK_TO_MATH,
        "Ink to Math",
        "Convert a handwritten equation to a typed equation.",
    )
    .undoable(),
    // History tab
    CommandSpec::new(
        ids::HISTORY_NEXT_UNREAD,
        "Next Unread",
        "Go to the next page with unread changes.",
    ),
    CommandSpec::new(
        ids::HISTORY_MARK_READ,
        "Mark as Read",
        "Mark the current page as read.",
    )
    .shortcut("Ctrl+Q"),
    CommandSpec::new(
        ids::HISTORY_SHOW_UNREAD,
        "Show Unread Changes",
        "Highlight unread changes in this notebook.",
    ),
    CommandSpec::new(
        ids::HISTORY_RECENT_EDITS,
        "Recent Edits",
        "List pages changed recently.",
    ),
    CommandSpec::new(
        ids::HISTORY_FIND_BY_AUTHOR,
        "Find by Author",
        "List changes grouped by author.",
    ),
    CommandSpec::new(
        ids::HISTORY_HIDE_AUTHORS,
        "Hide Authors",
        "Show or hide author initials next to notes.",
    ),
    CommandSpec::new(
        ids::HISTORY_PAGE_VERSIONS,
        "Page Versions",
        "Show earlier versions of the current page.",
    )
    .ready(),
    CommandSpec::new(
        ids::HISTORY_VERSIONS_SELECT,
        "Show Version",
        "Show an earlier version of the current page, read-only.",
    )
    .args(VERSION_SELECT_ARGS)
    .ready(),
    CommandSpec::new(
        ids::HISTORY_VERSIONS_RESTORE,
        "Restore Version",
        "Make an earlier version the current page. The text now on the page is kept as a version.",
    )
    .args(VERSION_FILE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::HISTORY_VERSIONS_DELETE,
        "Delete Version",
        "Delete an earlier version of the current page.",
    )
    .args(VERSION_SELECT_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::HISTORY_VERSIONS_CLOSE,
        "Close Page Versions",
        "Close the Page Versions pane.",
    )
    .ready(),
    CommandSpec::new(
        ids::HISTORY_RECYCLE_BIN,
        "Notebook Recycle Bin",
        "Show deleted pages and sections and restore them.",
    )
    .ready(),
    CommandSpec::new(
        ids::HISTORY_RECYCLE_RESTORE,
        "Restore",
        "Put a deleted page or section back where it was.",
    )
    .args(TRASH_SLOT_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::HISTORY_RECYCLE_DELETE,
        "Delete Permanently",
        "Delete one page or section from the Recycle Bin for good.",
    )
    .args(TRASH_SLOT_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::HISTORY_RECYCLE_EMPTY,
        "Empty Recycle Bin",
        "Delete everything in the Recycle Bin for good, after asking.",
    )
    .args(RECYCLE_EMPTY_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::HISTORY_RECYCLE_CANCEL,
        "Keep Recycle Bin",
        "Drop the Empty Recycle Bin question.",
    )
    .ready(),
    CommandSpec::new(
        ids::HISTORY_RECYCLE_CLOSE,
        "Close Recycle Bin",
        "Close the Notebook Recycle Bin pane.",
    )
    .ready(),
    // Review tab
    CommandSpec::new(
        ids::REVIEW_SPELLING,
        "Spelling",
        "Underline misspelled words as you type, or stop underlining them.",
    )
    .args(SPELLING_ARGS)
    .shortcut("F7")
    .ready(),
    CommandSpec::new(
        ids::SPELL_IGNORE,
        "Ignore All",
        "Stop flagging a word until NoteCraft closes.",
    )
    .args(SPELL_WORD_ARGS)
    .ready(),
    CommandSpec::new(
        ids::SPELL_ADD,
        "Add to Dictionary",
        "Add a word to your dictionary so it is never flagged.",
    )
    .args(SPELL_WORD_ARGS)
    .ready(),
    CommandSpec::new(
        ids::SPELL_REPLACE,
        "Replace Misspelling",
        "Replace the misspelled word at a position with a suggestion.",
    )
    .args(SPELL_REPLACE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::REVIEW_THESAURUS,
        "Thesaurus",
        "Find other words with a similar meaning.",
    )
    .shortcut("Shift+F7"),
    CommandSpec::new(
        ids::REVIEW_LANGUAGE,
        "Language",
        "Set the proofing language of the selection.",
    ),
    CommandSpec::new(
        ids::REVIEW_PASSWORD,
        "Password",
        "Protect the current section with a password.",
    ),
    CommandSpec::new(
        ids::REVIEW_LOCK_ALL,
        "Lock All",
        "Lock every password-protected section.",
    )
    .shortcut("Ctrl+Alt+L"),
    CommandSpec::new(
        ids::REVIEW_LINKED_NOTES,
        "Linked Notes",
        "Take notes linked to what you are viewing.",
    ),
    // View tab
    CommandSpec::new(
        ids::VIEW_NORMAL,
        "Normal View",
        "Show the ribbon and the navigation panes.",
    )
    .ready(),
    CommandSpec::new(ids::VIEW_FULL_PAGE, "Full Page View", "Show only the page.")
        .shortcut("F11")
        .ready(),
    CommandSpec::new(
        ids::VIEW_DOCK,
        "Dock to Desktop",
        "Dock the window to the side of the screen.",
    )
    .shortcut("Ctrl+Alt+D"),
    CommandSpec::new(
        ids::VIEW_NAVIGATION_TOGGLE,
        "Navigation Panes",
        "Show or hide the notebook, section, and page lists.",
    ),
    CommandSpec::new(
        ids::VIEW_RIBBON_TOGGLE,
        "Collapse the Ribbon",
        "Show only the ribbon tab names.",
    )
    .shortcut("Ctrl+F1")
    .ready(),
    CommandSpec::new(
        ids::VIEW_RIBBON_LAYOUT,
        "Ribbon Layout",
        "Use the classic or the simplified ribbon.",
    )
    .args(RIBBON_LAYOUT_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_RIBBON_SHOW,
        "Show Ribbon",
        "Always show the ribbon, show only its tabs, or hide it until the pointer reaches the top.",
    )
    .args(RIBBON_SHOW_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_PAGE_COLOR,
        "Page Color",
        "Set the background color of the page.",
    )
    .undoable()
    .args(REQUIRED_COLOR_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_RULE_LINES,
        "Rule Lines",
        "Show rule lines or a grid on the page.",
    )
    .undoable()
    .args(RULE_LINE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_RULE_LINE_COLOR,
        "Rule Line Color",
        "Set the color of the rule lines and grid on the page.",
    )
    .undoable()
    .args(REQUIRED_COLOR_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_HIDE_TITLE,
        "Hide Page Title",
        "Hide the title, date, and time of the page.",
    )
    .undoable(),
    CommandSpec::new(
        ids::VIEW_PAPER_SIZE,
        "Paper Size",
        "Set the paper size of the page.",
    )
    .undoable()
    .args(PAPER_SIZE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_SNAP_TO_GRID,
        "Snap to Grid",
        "Snap dragged objects to the rule lines or grid of the page.",
    )
    .args(ENABLED_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_ALIGNMENT_GUIDES,
        "Alignment Guides",
        "Snap dragged objects to nearby objects and show alignment guides.",
    )
    .args(ENABLED_ARGS)
    .ready(),
    CommandSpec::new(ids::VIEW_ZOOM_IN, "Zoom In", "Zoom in on the page.")
        .shortcut("Ctrl+Alt+=")
        .ready(),
    CommandSpec::new(ids::VIEW_ZOOM_OUT, "Zoom Out", "Zoom out of the page.")
        .shortcut("Ctrl+Alt+-")
        .ready(),
    CommandSpec::new(ids::VIEW_ZOOM, "Zoom", "Set the zoom level.")
        .args(ZOOM_ARGS)
        .ready(),
    CommandSpec::new(ids::VIEW_ZOOM_ACTUAL, "100%", "Zoom to 100 percent.").ready(),
    CommandSpec::new(
        ids::VIEW_ZOOM_PAGE_WIDTH,
        "Page Width",
        "Zoom so the page fills the window width.",
    )
    .ready(),
    CommandSpec::new(
        ids::VIEW_NEW_WINDOW,
        "New Window",
        "Open another window on the same notebooks, showing the page you pick there.",
    )
    .args(NEW_WINDOW_ARGS)
    .shortcut("Ctrl+M")
    .ready(),
    CommandSpec::new(ids::WINDOW_CLOSE, "Close Window", "Close one of the extra windows.")
        .args(WINDOW_CLOSE_ARGS)
        .ready(),
    CommandSpec::new(
        ids::VIEW_NEW_DOCKED_WINDOW,
        "New Docked Window",
        "Open another window docked to the side of the screen.",
    ),
    CommandSpec::new(
        ids::VIEW_THEME_SET,
        "Theme",
        "Switch to another theme preset.",
    )
    .args(THEME_ARGS)
    .ready(),
    CommandSpec::new(
        ids::VIEW_MODE_TOGGLE,
        "Dark Mode",
        "Switch between light and dark mode.",
    )
    .ready(),
    CommandSpec::new(
        ids::VIEW_MODE_SET,
        "Color Mode",
        "Use light, dark, or the system color mode.",
    )
    .args(MODE_ARGS)
    .ready(),
    // Help tab
    CommandSpec::new(ids::HELP_HELP, "Help", "Open the help for NoteCraft."),
    CommandSpec::new(
        ids::HELP_SUPPORT,
        "Support",
        "Find ways to get support for NoteCraft.",
    ),
    CommandSpec::new(
        ids::HELP_FEEDBACK,
        "Feedback",
        "Send feedback about NoteCraft.",
    ),
    CommandSpec::new(
        ids::HELP_TRAINING,
        "Show Training",
        "Show the training for NoteCraft.",
    ),
    CommandSpec::new(
        ids::HELP_WHATS_NEW,
        "What's New",
        "Show what changed in this version of NoteCraft.",
    )
    .ready(),
    // Dialogs: every dialog button is reachable by id (docs/control-protocol.md section 3.2)
    CommandSpec::new(
        ids::DIALOG_CLOSE,
        "Close Dialog",
        "Close the open dialog, as its Close, Cancel, or Esc does.",
    )
    .args(dialog::CLOSE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::DIALOG_ANSWER,
        "Answer Dialog",
        "Press a button of the open dialog, by its button id.",
    )
    .args(dialog::ANSWER_ARGS)
    .ready(),
    // Navigation: the notebook list, the section tabs, and the page list
    CommandSpec::new(
        ids::NAV_NOTEBOOK_SELECT,
        "Select Notebook",
        "Show a notebook, at its first section's first page.",
    )
    .args(NAV_ARGS)
    .ready(),
    CommandSpec::new(
        ids::NAV_SECTION_SELECT,
        "Select Section",
        "Show a section, at its first page.",
    )
    .args(NAV_ARGS)
    .ready(),
    CommandSpec::new(ids::NAV_PAGE_SELECT, "Select Page", "Show a page.")
        .args(NAV_ARGS)
        .ready(),
    CommandSpec::new(
        ids::SECTION_NEW,
        "New Section",
        "Add a section to the current notebook.",
    )
    .args(NEW_SECTION_ARGS)
    .undoable()
    .shortcut("Ctrl+T")
    .ready(),
    CommandSpec::new(
        ids::SECTION_GROUP_NEW,
        "New Section Group",
        "Add a section group to the current notebook.",
    )
    .args(NEW_SECTION_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::SECTION_RENAME,
        "Rename Section",
        "Rename a section or section group.",
    )
    .args(RENAME_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::SECTION_DELETE,
        "Delete Section",
        "Delete a section or section group. It goes to the trash folder of its notebook.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::SECTION_MOVE,
        "Move Section",
        "Move a section or section group into a group or to the top level.",
    )
    .args(SECTION_MOVE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::SECTION_SET_COLOR,
        "Section Color",
        "Set the color of a section or section group.",
    )
    .args(SET_COLOR_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_NEW,
        "Add Page",
        "Add a page to the current section.",
    )
    .args(NEW_PAGE_ARGS)
    .undoable()
    .shortcut("Ctrl+N")
    .ready(),
    CommandSpec::new(ids::PAGE_RENAME, "Rename Page", "Rename a page.")
        .args(RENAME_ARGS)
        .undoable()
        .ready(),
    CommandSpec::new(
        ids::PAGE_DELETE,
        "Delete Page",
        "Delete a page. It goes to the trash folder of its notebook.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::PAGE_MOVE,
        "Move Page",
        "Move a page to another place in its section or to another section.",
    )
    .args(PAGE_MOVE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_SET_LEVEL,
        "Set Page Level",
        "Set how far a page is indented as a subpage.",
    )
    .args(PAGE_LEVEL_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_MAKE_SUBPAGE,
        "Make Subpage",
        "Make a page a subpage of the page above it.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_COLLAPSE_SUBPAGES,
        "Collapse Subpages",
        "Fold the subpages of a page away in the page list.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_EXPAND_SUBPAGES,
        "Expand Subpages",
        "Show the subpages of a page in the page list again.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_PROMOTE_SUBPAGE,
        "Promote Subpage",
        "Move a subpage up one level.",
    )
    .args(OPTIONAL_ID_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::NOTEBOOK_RENAME,
        "Rename Notebook",
        "Rename a notebook. Its folder keeps its name.",
    )
    .args(RENAME_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::NOTEBOOK_SET_COLOR,
        "Notebook Color",
        "Set the color of a notebook.",
    )
    .args(SET_COLOR_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_CONVERT_TO_MARKDOWN,
        "Convert to Markdown",
        "Turn the page into a plain markdown page. Ink and note positions are removed.",
    )
    .args(CONVERT_ARGS)
    .destructive()
    .ready(),
    CommandSpec::new(
        ids::PAGE_REPAIR_CANVAS,
        "Repair Page Layout",
        "Replace the unreadable ink and layout data of the page with a fresh block that keeps what could be read. The old file is kept in the notebook history folder.",
    )
    .ready(),
    CommandSpec::new(
        ids::PAGE_CONVERT_ENCODING,
        "Convert to UTF-8",
        "Rewrite a page that is not saved as UTF-8 text as UTF-8 so it can be edited. The original file is kept in the notebook history folder. Not undoable.",
    )
    .ready(),
    CommandSpec::new(
        ids::LINK_FOLLOW,
        "Open Linked Page",
        "Go to the page a link points to. A link to a page that does not exist adds the page to the current section.",
    )
    .args(LINK_FOLLOW_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::PAGE_COPY_LINK,
        "Copy Link to Page",
        "Copy a notecraft:// link to the page. The page gets an id first if it has none.",
    )
    .args(PAGE_COPY_LINK_ARGS)
    .ready(),
    CommandSpec::new(
        ids::LINK_OPEN_URL,
        "Open Link",
        "Open the page a notecraft:// link points to, in any notebook NoteCraft knows.",
    )
    .args(LINK_OPEN_URL_ARGS)
    .ready(),
    CommandSpec::new(
        ids::LINKS_CONVERT_PASTED_URL,
        "Convert to Page Link",
        "Turn the pasted notecraft:// link into a page link written with double brackets.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::LINKS_KEEP_PASTED_URL,
        "Keep as Link",
        "Keep the pasted notecraft:// link as it is.",
    )
    .ready(),
    CommandSpec::new(
        ids::NAV_BACK,
        "Back",
        "Go back to the page shown before this one.",
    )
    .shortcut("Alt+Left")
    .ready(),
    CommandSpec::new(
        ids::NAV_FORWARD,
        "Forward",
        "Go forward again after going back.",
    )
    .shortcut("Alt+Right")
    .ready(),
    CommandSpec::new(
        ids::QAT_ADD,
        "Add to Quick Access Toolbar",
        "Put a command on the Quick Access Toolbar above the ribbon.",
    )
    .args(QAT_COMMAND_ARGS)
    .ready(),
    CommandSpec::new(
        ids::QAT_REMOVE,
        "Remove from Quick Access Toolbar",
        "Take a command off the Quick Access Toolbar.",
    )
    .args(QAT_COMMAND_ARGS)
    .ready(),
    CommandSpec::new(
        ids::QAT_RESET,
        "Reset Quick Access Toolbar",
        "Put the Quick Access Toolbar back to Undo, Redo, and Back.",
    )
    .ready(),
    CommandSpec::new(
        ids::QAT_MOVE,
        "Move on Quick Access Toolbar",
        "Move a command of the Quick Access Toolbar to another place.",
    )
    .args(QAT_MOVE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::QAT_POSITION,
        "Quick Access Toolbar Position",
        "Show the Quick Access Toolbar above or below the ribbon.",
    )
    .args(QAT_POSITION_ARGS)
    .ready(),
    CommandSpec::new(
        ids::LINK_PICKER_OPEN,
        "Link to Page",
        "Open the list of pages to link to, as typing double brackets does.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::LINK_PICKER_CHOOSE,
        "Insert Page Link",
        "Put a link to a page from the page list into the text.",
    )
    .args(LINK_PICKER_CHOOSE_ARGS)
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::LINK_PICKER_MOVE,
        "Move in Page List",
        "Highlight another page in the page list.",
    )
    .args(LINK_PICKER_MOVE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::LINK_PICKER_CLOSE,
        "Close Page List",
        "Close the page list without inserting a link.",
    )
    .ready(),
    CommandSpec::new(
        ids::LINKS_UPDATE_ON_RENAME,
        "Update Links When Pages Are Renamed",
        "Rewrite page links when a page is renamed or moved in NoteCraft so they keep working.",
    )
    .args(LINKS_UPDATE_ON_RENAME_ARGS)
    .ready(),
    CommandSpec::new(
        ids::LINKS_FIX_AFTER_RENAME,
        "Update Links",
        "Rewrite the links to a page that was renamed outside NoteCraft.",
    )
    .undoable()
    .ready(),
    CommandSpec::new(
        ids::LINKS_FIX_DISMISS,
        "Not Now",
        "Close the offer to update links after a rename made outside NoteCraft.",
    )
    .ready(),
    CommandSpec::new(
        ids::SEARCH_OPEN,
        "Search",
        "Show the search box and results.",
    )
    .shortcut("Ctrl+E")
    .ready(),
    CommandSpec::new(
        ids::SEARCH_ALL,
        "Search All Notebooks",
        "Show the search box and look in every open notebook.",
    )
    .ready(),
    CommandSpec::new(
        ids::SEARCH_RUN,
        "Run Search",
        "Search page titles and text and show the results.",
    )
    .args(SEARCH_RUN_ARGS)
    .ready(),
    CommandSpec::new(
        ids::SEARCH_SET_SCOPE,
        "Search Scope",
        "Choose where a search looks.",
    )
    .args(SEARCH_SCOPE_ARGS)
    .ready(),
    CommandSpec::new(
        ids::SEARCH_SET_SORT,
        "Sort Search Results",
        "Choose how search results are ordered.",
    )
    .args(SEARCH_SORT_ARGS)
    .ready(),
    CommandSpec::new(
        ids::SEARCH_CLOSE,
        "Close Search",
        "Hide the search box and results.",
    )
    .ready(),
];

/// The handler of every Ready command.
static HANDLERS: &[(CommandId, Handler)] = &[
    (ids::FILE_NEW_NOTEBOOK, file::new_notebook),
    (ids::FILE_OPEN_NOTEBOOK, file::open_notebook),
    (ids::FILE_OPEN, file::open_file),
    (ids::FILE_EXPORT_PDF, export::export_pdf),
    (ids::FILE_PRINT, print::print),
    (ids::FILE_PRINT_PREVIEW, print::print_preview),
    (ids::FILE_EXPORT_HTML, export::export_html),
    (ids::FILE_EXPORT_ZIP, export::export_zip),
    (ids::FILE_IMPORT_ONENOTE, onenote::import_onenote),
    (
        ids::FILE_EXPORT_ONENOTE_SECTION,
        onenote_export::export_onenote_section,
    ),
    (
        ids::FILE_EXPORT_ONENOTE_PACKAGE,
        onenote_export::export_onenote_package,
    ),
    (
        ids::FILE_EXPORT_ONENOTE_NOTEBOOK,
        onenote_export::export_onenote_notebook,
    ),
    (ids::FILE_EXPORT_MARKDOWN, markdown_export::export_markdown),
    (
        ids::FILE_SAVE_AS_MARKDOWN,
        markdown_export::save_as_markdown,
    ),
    (ids::FILE_SAVE_AS, onenote_format::save_as),
    (ids::FILE_SYNC_ONENOTE, onenote_format::sync_now),
    (ids::NOTEBOOK_CONVERT, onenote_format::convert),
    (ids::NOTEBOOK_FORMAT, onenote_format::format),
    (ids::FILE_NOTEBOOK_PROPERTIES, onenote_format::properties),
    (ids::FILE_NOTEBOOK_OPEN_FOLDER, onenote_format::open_folder),
    (
        ids::NOTEBOOK_ONENOTE_CONFIRM_SAVE,
        onenote_format::confirm_save,
    ),
    (
        ids::NOTEBOOK_ONENOTE_CANCEL_SAVE,
        onenote_format::cancel_save,
    ),
    (ids::FILE_RECENT_CLEAR, file::recent_clear),
    (ids::FILE_RECENT_REMOVE, file::recent_remove),
    (ids::FILE_ABOUT, file::about),
    (ids::HELP_WHATS_NEW, file::whats_new),
    (ids::DIALOG_CLOSE, dialog::close),
    (ids::DIALOG_ANSWER, dialog::answer),
    (ids::FILE_COPY_ABOUT_INFO, file::copy_about_info),
    (ids::FILE_RESTORE_UNSAVED, file::restore_unsaved),
    (ids::FILE_DISCARD_UNSAVED, file::discard_unsaved),
    (ids::FILE_KEEP_MY_VERSION, file::keep_my_version),
    (ids::FILE_USE_OUTSIDE_VERSION, file::use_outside_version),
    (ids::VIEW_THEME_SET, theme::theme_set),
    (ids::VIEW_MODE_TOGGLE, theme::mode_toggle),
    (ids::VIEW_MODE_SET, theme::mode_set),
    (ids::VIEW_RIBBON_TOGGLE, layout::ribbon_toggle),
    (ids::VIEW_RIBBON_LAYOUT, layout::ribbon_layout),
    (ids::VIEW_RIBBON_SHOW, layout::ribbon_show),
    (ids::VIEW_FULL_PAGE, layout::full_page),
    (ids::VIEW_NORMAL, layout::normal),
    (ids::VIEW_PAGE_COLOR, canvas::page_color),
    (ids::VIEW_RULE_LINES, canvas::rule_lines),
    (ids::VIEW_RULE_LINE_COLOR, canvas::rule_line_color),
    (ids::VIEW_PAPER_SIZE, canvas::paper_size),
    (ids::VIEW_ZOOM_IN, canvas::zoom_in),
    (ids::VIEW_ZOOM_OUT, canvas::zoom_out),
    (ids::VIEW_ZOOM, canvas::zoom),
    (ids::VIEW_ZOOM_ACTUAL, canvas::zoom_actual),
    (ids::VIEW_ZOOM_PAGE_WIDTH, canvas::zoom_page_width),
    (ids::DRAW_TYPE, draw::draw_type),
    (ids::DRAW_PEN, draw::draw_pen),
    (ids::DRAW_HIGHLIGHTER, draw::draw_highlighter),
    (ids::DRAW_ERASER, draw::draw_eraser),
    (ids::INK_ERASE, draw::erase),
    (ids::DRAW_TOOL_SELECT, draw::tool_select),
    (ids::DRAW_TOOL_ADD, draw::tool_add),
    (ids::DRAW_TOOL_DELETE, draw::tool_delete),
    (ids::DRAW_EYEDROPPER, draw::eyedropper),
    (ids::DRAW_ALWAYS_RULE_LINES, draw::always_rule_lines),
    (ids::DRAW_COLOR, draw::draw_color),
    (ids::DRAW_THICKNESS, draw::draw_thickness),
    (ids::INK_ADD_STROKE, draw::add_stroke),
    (ids::DRAW_INK_TO_SHAPE, ink_shape::toggle),
    (ids::DRAW_TOUCH, touch::toggle),
    (ids::INK_TO_SHAPE, ink_shape::to_shape),
    (ids::DRAW_INK_REPLAY, replay::ink_replay),
    (ids::REPLAY_PLAY, replay::play),
    (ids::REPLAY_SPEED, replay::speed),
    (ids::REPLAY_PAUSE, replay::pause),
    (ids::REPLAY_REWIND, replay::rewind),
    (ids::REPLAY_SKIP_BACK, replay::skip_back),
    (ids::REPLAY_SKIP_FORWARD, replay::skip_forward),
    (ids::REPLAY_SEEK, replay::seek),
    (ids::REPLAY_ADVANCE, replay::advance),
    (ids::REPLAY_CLOSE, replay::close),
    (ids::DRAW_SHAPE, shape::draw_shape),
    (ids::DRAW_RULER, shape::ruler),
    (ids::SHAPE_INSERT, shape::insert),
    (ids::SHAPE_MOVE, shape::move_shape),
    (ids::SHAPE_RESIZE, shape::resize),
    (ids::SHAPE_ROTATE, shape::rotate),
    (ids::SHAPE_DELETE, shape::delete),
    (ids::SHAPE_SET_STYLE, shape::set_style),
    (ids::SHAPE_SELECT, shape::select),
    (ids::DRAW_LASSO, draw::draw_lasso),
    (ids::INSERT_SPACE, draw::insert_space_tool),
    (ids::SELECT_REGION, select::region),
    (ids::SELECT_SET, select::set),
    (ids::SELECT_CLEAR, select::clear),
    (ids::SELECT_MOVE, select::move_selection),
    (ids::SELECT_DELETE, select::delete),
    (ids::SPACE_INSERT, select::insert_space),
    (ids::DRAW_BRING_TO_FRONT, select::bring_to_front),
    (ids::DRAW_BRING_FORWARD, select::bring_forward),
    (ids::DRAW_SEND_BACKWARD, select::send_backward),
    (ids::DRAW_SEND_TO_BACK, select::send_to_back),
    (ids::VIEW_SNAP_TO_GRID, select::snap_to_grid),
    (ids::VIEW_ALIGNMENT_GUIDES, select::alignment_guides),
    (ids::INSERT_PICTURE, attach::insert_picture),
    (ids::INSERT_EQUATION, equation::insert_equation),
    (ids::REVIEW_SPELLING, spell::toggle),
    (ids::SPELL_IGNORE, spell::ignore),
    (ids::SPELL_ADD, spell::add),
    (ids::SPELL_REPLACE, spell::replace),
    (ids::INSERT_TABLE, table::insert_table),
    (ids::TABLE_INSERT_ABOVE, table::insert_above),
    (ids::TABLE_INSERT_BELOW, table::insert_below),
    (ids::TABLE_INSERT_LEFT, table::insert_left),
    (ids::TABLE_INSERT_RIGHT, table::insert_right),
    (ids::TABLE_DELETE_ROWS, table::delete_rows),
    (ids::TABLE_DELETE_COLUMNS, table::delete_columns),
    (ids::TABLE_DELETE, table::delete_table),
    (ids::TABLE_SELECT_CELL, table::select_cell),
    (ids::TABLE_SELECT_ROW, table::select_row),
    (ids::TABLE_SELECT_COLUMN, table::select_column),
    (ids::TABLE_SELECT, table::select_table),
    (ids::TABLE_HEADER_ROW, table::header_row),
    (ids::TABLE_ALIGN, table::align),
    (ids::INSERT_FILE_ATTACHMENT, attach::insert_file),
    (ids::INSERT_FILE_PRINTOUT, attach::insert_file_printout),
    (ids::EDIT_PASTE_PICTURE, attach::paste_picture),
    (ids::PICTURE_RESIZE, attach::resize_picture),
    (ids::PICTURE_MOVE, attach::move_picture),
    (ids::ATTACHMENT_MOVE, attach::move_attachment),
    (ids::ATTACHMENT_OPEN, attach::open_attachment),
    (ids::TEXT_SET_CARET, text::set_caret),
    (ids::TEXT_CLEAR_CARET, text::clear_caret),
    (ids::TEXT_MOVE, text::move_caret),
    (ids::TEXT_INSERT, text::insert),
    (ids::INSERT_DATE, stamp::date),
    (ids::INSERT_TIME, stamp::time),
    (ids::INSERT_DATE_TIME, stamp::date_time),
    (ids::TEXT_DELETE, text::delete),
    (ids::TEXT_ENTER, text::enter),
    (ids::TEXT_TAB, text::tab),
    (ids::CONTAINER_NEW, text::container_new),
    (ids::CONTAINER_MOVE, text::container_move),
    (ids::CONTAINER_RESIZE, text::container_resize),
    (ids::EDIT_CUT, text::cut),
    (ids::EDIT_COPY, text::copy),
    (ids::EDIT_PASTE, text::paste),
    (ids::EDIT_PASTE_TEXT_ONLY, text::paste_text_only),
    (ids::EDIT_SELECT_ALL, text::select_all),
    (ids::EDIT_DELETE, text::edit_delete),
    (ids::FORMAT_FONT_FAMILY, format::font_family),
    (ids::FORMAT_FONT_SIZE, format::font_size),
    (ids::FORMAT_BULLETS, format::bullets),
    (ids::FORMAT_NUMBERING, format::numbering),
    (ids::FORMAT_OUTDENT, format::outdent),
    (ids::FORMAT_INDENT, format::indent),
    (ids::FORMAT_CLEAR, format::clear),
    (ids::FORMAT_BOLD, format::bold),
    (ids::FORMAT_ITALIC, format::italic),
    (ids::FORMAT_UNDERLINE, format::underline),
    (ids::FORMAT_STRIKETHROUGH, format::strikethrough),
    (ids::FORMAT_SUBSCRIPT, format::subscript),
    (ids::FORMAT_SUPERSCRIPT, format::superscript),
    (ids::FORMAT_HIGHLIGHT, format::highlight),
    (ids::FORMAT_FONT_COLOR, format::font_color),
    (ids::FORMAT_ALIGN_LEFT, format::align_left),
    (ids::FORMAT_ALIGN_CENTER, format::align_center),
    (ids::FORMAT_ALIGN_RIGHT, format::align_right),
    (ids::STYLE_APPLY, format::style_apply),
    (ids::TAG_TODO, format::todo),
    (ids::EDIT_FIND, find::open),
    (ids::EDIT_FIND_SET_QUERY, find::set_query),
    (ids::EDIT_FIND_NEXT, find::next),
    (ids::EDIT_FIND_PREVIOUS, find::previous),
    (ids::EDIT_FIND_CLOSE, find::close),
    (ids::TAG_APPLY, tags::apply),
    (ids::TAG_REMOVE, tags::remove),
    (ids::TAG_CUSTOMIZE, tags::customize),
    (ids::TAG_CUSTOM_ADD, tags::custom_add),
    (ids::TAG_CUSTOM_EDIT, tags::custom_edit),
    (ids::TAG_CUSTOM_DELETE, tags::custom_delete),
    (ids::TAG_EDIT, tags::edit),
    (ids::TAG_HIDE, tags::hide),
    (ids::TAG_MOVE, tags::move_tag),
    (ids::TAG_RESET, tags::reset),
    (ids::TAG_RESET_ALL, tags::reset_all),
    (ids::TAG_APPLY_NTH, tags::apply_nth),
    (ids::EDIT_UNDO, edit::undo),
    (ids::EDIT_REDO, edit::redo),
    (ids::NAV_NOTEBOOK_SELECT, nav::notebook_select),
    (ids::NAV_SECTION_SELECT, nav::section_select),
    (ids::NAV_PAGE_SELECT, nav::page_select),
    (ids::LINK_FOLLOW, links::follow),
    (ids::PAGE_COPY_LINK, url::copy_link),
    (ids::LINK_OPEN_URL, url::open_url),
    (ids::LINKS_CONVERT_PASTED_URL, url::convert_pasted_url),
    (ids::LINKS_KEEP_PASTED_URL, url::keep_pasted_url),
    (ids::NAV_BACK, window::back),
    (ids::NAV_FORWARD, window::forward),
    (ids::VIEW_NEW_WINDOW, window::new_window),
    (ids::WINDOW_CLOSE, window::close_window),
    (ids::QAT_ADD, window::qat_add),
    (ids::QAT_REMOVE, window::qat_remove),
    (ids::QAT_RESET, window::qat_reset),
    (ids::QAT_MOVE, window::qat_move),
    (ids::QAT_POSITION, window::qat_position),
    (ids::LINK_PICKER_OPEN, links::picker_open),
    (ids::LINK_PICKER_CHOOSE, links::picker_choose),
    (ids::LINK_PICKER_MOVE, links::picker_move),
    (ids::LINK_PICKER_CLOSE, links::picker_close),
    (ids::HISTORY_PAGE_VERSIONS, history::page_versions),
    (ids::HISTORY_VERSIONS_SELECT, history::versions_select),
    (ids::HISTORY_VERSIONS_RESTORE, history::versions_restore),
    (ids::HISTORY_VERSIONS_DELETE, history::versions_delete),
    (ids::HISTORY_VERSIONS_CLOSE, history::versions_close),
    (ids::HISTORY_RECYCLE_BIN, history::recycle_bin),
    (ids::HISTORY_RECYCLE_RESTORE, history::recycle_restore),
    (ids::HISTORY_RECYCLE_DELETE, history::recycle_delete),
    (ids::HISTORY_RECYCLE_EMPTY, history::recycle_empty),
    (ids::HISTORY_RECYCLE_CANCEL, history::recycle_cancel),
    (ids::HISTORY_RECYCLE_CLOSE, history::recycle_close),
    (ids::INSERT_PAGE_TEMPLATE, templates::page_template),
    (ids::INSERT_PAGE_TEMPLATE_SAVE, templates::save),
    (ids::INSERT_PAGE_TEMPLATE_DELETE, templates::delete),
    (
        ids::INSERT_PAGE_TEMPLATE_DEFAULT,
        templates::default_for_section,
    ),
    (ids::INSERT_PAGE_TEMPLATE_CLOSE, templates::close),
    (ids::TAG_FIND, tag_summary::find),
    (ids::TAG_SUMMARY_SET_SCOPE, tag_summary::set_scope),
    (ids::TAG_SUMMARY_SET_GROUP, tag_summary::set_group),
    (ids::TAG_SUMMARY_SET_UNCHECKED, tag_summary::set_unchecked),
    (ids::TAG_SUMMARY_REFRESH, tag_summary::refresh),
    (ids::TAG_SUMMARY_OPEN_ITEM, tag_summary::open_item),
    (ids::TAG_SUMMARY_CREATE_PAGE, tag_summary::create_page),
    (ids::TAG_SUMMARY_CLOSE, tag_summary::close),
    (ids::LINKS_UPDATE_ON_RENAME, links::update_on_rename),
    (ids::LINKS_FIX_AFTER_RENAME, links::fix_after_rename),
    (ids::LINKS_FIX_DISMISS, links::fix_dismiss),
    (ids::SEARCH_OPEN, search::open),
    (ids::SEARCH_ALL, search::all),
    (ids::SEARCH_RUN, search::run),
    (ids::SEARCH_SET_SCOPE, search::set_scope),
    (ids::SEARCH_SET_SORT, search::set_sort),
    (ids::SEARCH_CLOSE, search::close),
    (ids::FILE_CLOSE_NOTEBOOK, structure::close_notebook),
    (ids::SECTION_NEW, structure::section_new),
    (ids::SECTION_GROUP_NEW, structure::section_group_new),
    (ids::SECTION_RENAME, structure::section_rename),
    (ids::SECTION_DELETE, structure::section_delete),
    (ids::SECTION_MOVE, structure::section_move),
    (ids::SECTION_SET_COLOR, structure::section_set_color),
    (ids::PAGE_NEW, structure::page_new),
    (ids::PAGE_RENAME, structure::page_rename),
    (ids::PAGE_DELETE, structure::page_delete),
    (ids::PAGE_MOVE, structure::page_move),
    (ids::PAGE_SET_LEVEL, structure::page_set_level),
    (ids::PAGE_MAKE_SUBPAGE, structure::page_make_subpage),
    (
        ids::PAGE_COLLAPSE_SUBPAGES,
        structure::page_collapse_subpages,
    ),
    (ids::PAGE_EXPAND_SUBPAGES, structure::page_expand_subpages),
    (ids::PAGE_PROMOTE_SUBPAGE, structure::page_promote_subpage),
    (ids::NOTEBOOK_RENAME, structure::notebook_rename),
    (ids::NOTEBOOK_SET_COLOR, structure::notebook_set_color),
    (ids::PAGE_CONVERT_TO_MARKDOWN, page::convert_to_markdown),
    (ids::PAGE_REPAIR_CANVAS, page::repair_canvas),
    (ids::PAGE_CONVERT_ENCODING, page::convert_to_utf8),
];

/// The handler for `id`, if it has one.
pub(super) fn handler(id: CommandId) -> Option<Handler> {
    HANDLERS
        .iter()
        .find(|(handled, _)| *handled == id)
        .map(|(_, handler)| *handler)
}

/// Every id with a handler, for tests.
#[cfg(test)]
pub(super) fn handled_ids() -> impl Iterator<Item = CommandId> {
    HANDLERS.iter().map(|(id, _)| *id)
}

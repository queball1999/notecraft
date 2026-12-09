//! Every command id, grouped by where the command lives in the UI.
//!
//! Ids are stable once released (docs/architecture.md section 4). Each one matches
//! `^[a-z]+(\.[a-z_]+)+$`. Labels, descriptions, and default shortcuts are in the
//! built-in command table (`cmd/builtin.rs`).

use super::CommandId;

/// Declares the id constants and [`ALL`], the list of every one of them.
macro_rules! command_ids {
    ($($(#[doc = $doc:literal])* $name:ident = $id:literal;)*) => {
        $($(#[doc = $doc])* pub const $name: CommandId = CommandId::new($id);)*

        /// Every id declared in this module, in declaration order.
        pub const ALL: &[CommandId] = &[$($name),*];
    };
}

command_ids! {
    // File tab (backstage view)
    /// Create a notebook in a folder you choose.
    FILE_NEW_NOTEBOOK = "file.new_notebook";
    /// Open a notebook folder.
    FILE_OPEN_NOTEBOOK = "file.open_notebook";
    /// Open a .md or .notecraft page file.
    FILE_OPEN = "file.open";
    /// Remove every notebook and page from the recent list.
    FILE_RECENT_CLEAR = "file.recent.clear";
    /// Remove one notebook or page from the recent list.
    FILE_RECENT_REMOVE = "file.recent.remove";
    /// Show the open notebooks and where they are stored.
    FILE_INFO = "file.info";
    /// Rename the notebook, change its color, or show its folder.
    FILE_NOTEBOOK_PROPERTIES = "file.notebook_properties";
    /// Show the folder of a notebook in the file manager.
    FILE_NOTEBOOK_OPEN_FOLDER = "file.notebook_open_folder";
    /// Close the current notebook.
    FILE_CLOSE_NOTEBOOK = "file.close_notebook";
    /// Print the current page.
    FILE_PRINT = "file.print";
    /// Preview pages before printing them.
    FILE_PRINT_PREVIEW = "file.print_preview";
    /// Export a page, section, or notebook to PDF, HTML, or a zip file.
    FILE_EXPORT = "file.export";
    /// Export the page or section shown to a PDF file.
    FILE_EXPORT_PDF = "file.export_pdf";
    /// Export the page or section shown to one self-contained HTML file.
    FILE_EXPORT_HTML = "file.export_html";
    /// Export the notebook shown as a zip of its folder, without the search index.
    FILE_EXPORT_ZIP = "file.export_zip";
    /// Convert a OneNote file (.one, .onetoc2, or .onepkg) into a new notebook folder.
    FILE_IMPORT_ONENOTE = "file.import_onenote";
    /// Export the section shown as a OneNote section file (.one).
    FILE_EXPORT_ONENOTE_SECTION = "file.export_onenote_section";
    /// Export the notebook as a OneNote package (.onepkg).
    FILE_EXPORT_ONENOTE_PACKAGE = "file.export_onenote_package";
    /// Export the notebook as a folder of OneNote files (.onetoc2 and .one).
    FILE_EXPORT_ONENOTE_NOTEBOOK = "file.export_onenote_notebook";
    /// Export the page, section, or notebook shown as Markdown (a copy; the notebook stays).
    FILE_EXPORT_MARKDOWN = "file.export_markdown";
    /// Save the notebook shown as a Markdown notebook folder and open that folder instead.
    FILE_SAVE_AS_MARKDOWN = "file.save_as_markdown";
    /// Save a copy of the notebook or section in another format.
    FILE_SAVE_AS = "file.save_as";
    /// Write the unsaved pages of a notebook stored in OneNote format to its files now.
    FILE_SYNC_ONENOTE = "file.sync_onenote";
    /// Switch the notebook between the Markdown folder and OneNote format.
    NOTEBOOK_CONVERT = "notebook.convert";
    /// Report the storage format of the notebook shown.
    NOTEBOOK_FORMAT = "notebook.format";
    /// Save the page that asked before losing content in OneNote format.
    NOTEBOOK_ONENOTE_CONFIRM_SAVE = "notebook.onenote_confirm_save";
    /// Keep editing a page instead of saving it in OneNote format.
    NOTEBOOK_ONENOTE_CANCEL_SAVE = "notebook.onenote_cancel_save";
    /// Open the NoteCraft settings.
    FILE_OPTIONS = "file.options";
    /// Show the version, build, and licenses.
    FILE_ABOUT = "file.about";
    /// Copy the version, build, and system details to the clipboard for a bug report.
    FILE_COPY_ABOUT_INFO = "file.copy_about_info";
    /// Put back the unsaved text found from the last session.
    FILE_RESTORE_UNSAVED = "file.restore_unsaved";
    /// Throw away the unsaved text found from the last session.
    FILE_DISCARD_UNSAVED = "file.discard_unsaved";
    /// Keep the text on the page when the file also changed outside NoteCraft.
    FILE_KEEP_MY_VERSION = "file.keep_my_version";
    /// Replace the text on the page with the version changed outside NoteCraft.
    FILE_USE_OUTSIDE_VERSION = "file.use_outside_version";

    // Home tab: Clipboard group
    /// Move the selection to the clipboard.
    EDIT_CUT = "edit.cut";
    /// Copy the selection to the clipboard.
    EDIT_COPY = "edit.copy";
    /// Paste from the clipboard.
    EDIT_PASTE = "edit.paste";
    /// Paste and keep the formatting of the copied content.
    EDIT_PASTE_KEEP_FORMATTING = "edit.paste_keep_formatting";
    /// Paste and match the formatting around the cursor.
    EDIT_PASTE_MERGE_FORMATTING = "edit.paste_merge_formatting";
    /// Paste plain text without formatting.
    EDIT_PASTE_TEXT_ONLY = "edit.paste_text_only";
    /// Paste the clipboard content as a picture.
    EDIT_PASTE_PICTURE = "edit.paste_picture";
    /// Copy formatting from the selection and apply it to the next text you select.
    EDIT_FORMAT_PAINTER = "edit.format_painter";

    // Editing commands shared by the Quick Access Toolbar, the Draw tab, and shortcuts
    /// Undo the last change.
    EDIT_UNDO = "edit.undo";
    /// Redo the last undone change.
    EDIT_REDO = "edit.redo";
    /// Select everything in the current container, then on the page.
    EDIT_SELECT_ALL = "edit.select_all";
    /// Delete the selection.
    EDIT_DELETE = "edit.delete";
    /// Find text on the current page.
    EDIT_FIND = "edit.find";
    /// Change the text to find on the current page.
    EDIT_FIND_SET_QUERY = "edit.find.set_query";
    /// Go to the next match on the current page.
    EDIT_FIND_NEXT = "edit.find.next";
    /// Go to the previous match on the current page.
    EDIT_FIND_PREVIOUS = "edit.find.previous";
    /// Close the find bar.
    EDIT_FIND_CLOSE = "edit.find.close";

    // Home tab: Basic Text group
    /// Set the font family of the selection.
    FORMAT_FONT_FAMILY = "format.font_family";
    /// Set the font size of the selection.
    FORMAT_FONT_SIZE = "format.font_size";
    /// Start or remove a bulleted list.
    FORMAT_BULLETS = "format.bullets";
    /// Start or remove a numbered list.
    FORMAT_NUMBERING = "format.numbering";
    /// Move the paragraph one level left.
    FORMAT_OUTDENT = "format.outdent";
    /// Move the paragraph one level right.
    FORMAT_INDENT = "format.indent";
    /// Remove all formatting from the selection.
    FORMAT_CLEAR = "format.clear";
    /// Make the selection bold.
    FORMAT_BOLD = "format.bold";
    /// Make the selection italic.
    FORMAT_ITALIC = "format.italic";
    /// Underline the selection.
    FORMAT_UNDERLINE = "format.underline";
    /// Draw a line through the selection.
    FORMAT_STRIKETHROUGH = "format.strikethrough";
    /// Make the selection subscript.
    FORMAT_SUBSCRIPT = "format.subscript";
    /// Make the selection superscript.
    FORMAT_SUPERSCRIPT = "format.superscript";
    /// Highlight the selection with a color.
    FORMAT_HIGHLIGHT = "format.highlight";
    /// Set the text color of the selection.
    FORMAT_FONT_COLOR = "format.font_color";
    /// Align the paragraph to the left.
    FORMAT_ALIGN_LEFT = "format.align_left";
    /// Center the paragraph.
    FORMAT_ALIGN_CENTER = "format.align_center";
    /// Align the paragraph to the right.
    FORMAT_ALIGN_RIGHT = "format.align_right";

    // Home tab: Styles group
    /// Apply a heading or paragraph style to the selection.
    STYLE_APPLY = "style.apply";

    // Home tab: Tags group
    /// Apply a note tag to the selected paragraph.
    TAG_APPLY = "tag.apply";
    /// Add or check a To Do checkbox on the selected paragraph.
    TAG_TODO = "tag.todo";
    /// Remove all note tags from the selected paragraph.
    TAG_REMOVE = "tag.remove";
    /// List every tagged note in the Tags Summary pane.
    TAG_FIND = "tag.find";
    /// Choose where the Tags Summary looks (same scopes as search).
    TAG_SUMMARY_SET_SCOPE = "tag.summary.set_scope";
    /// Choose how the Tags Summary groups its items: tag name, section, page title, or date.
    TAG_SUMMARY_SET_GROUP = "tag.summary.set_group";
    /// Show only the unchecked items in the Tags Summary.
    TAG_SUMMARY_SET_UNCHECKED = "tag.summary.set_unchecked";
    /// Read the tags index again and refresh the Tags Summary.
    TAG_SUMMARY_REFRESH = "tag.summary.refresh";
    /// Show the page of a Tags Summary item with the caret at its paragraph.
    TAG_SUMMARY_OPEN_ITEM = "tag.summary.open_item";
    /// Write a Tags Summary page listing the items shown.
    TAG_SUMMARY_CREATE_PAGE = "tag.summary.create_page";
    /// Hide the Tags Summary pane.
    TAG_SUMMARY_CLOSE = "tag.summary.close";
    /// Add, change, or reorder the note tags in the gallery.
    TAG_CUSTOMIZE = "tag.customize";
    /// Add a custom note tag to the gallery.
    TAG_CUSTOM_ADD = "tag.custom_add";
    /// Rename a custom note tag or change its icon or colors.
    TAG_CUSTOM_EDIT = "tag.custom_edit";
    /// Remove a custom note tag from the gallery.
    TAG_CUSTOM_DELETE = "tag.custom_delete";
    /// Change the name, icon, or colors of any note tag, a default one included.
    TAG_EDIT = "tag.edit";
    /// Take a default note tag out of the gallery.
    TAG_HIDE = "tag.hide";
    /// Move a note tag up or down the gallery list.
    TAG_MOVE = "tag.move";
    /// Give a default note tag its built-in name, icon, and colors back.
    TAG_RESET = "tag.reset";
    /// Put the built-in tag list back: hidden tags return, defaults look as built.
    TAG_RESET_ALL = "tag.reset_all";
    /// Apply the note tag at a position of the gallery list (Ctrl+1 to Ctrl+9).
    TAG_APPLY_NTH = "tag.apply_nth";

    // Home tab: Email and Meetings groups
    /// Send the current page as an email.
    EMAIL_PAGE = "email.page";
    /// Insert the details of a meeting on the page.
    MEETING_DETAILS = "meeting.details";

    // Insert tab
    /// Add or remove space on the page by dragging.
    INSERT_SPACE = "insert.space";
    /// Insert a table.
    INSERT_TABLE = "insert.table";
    /// Attach a file to the page as an icon.
    INSERT_FILE_ATTACHMENT = "insert.file_attachment";
    /// Insert the pages of a file as pictures.
    INSERT_FILE_PRINTOUT = "insert.file_printout";
    /// Insert a picture from a file.
    INSERT_PICTURE = "insert.picture";
    /// Set the display width of a picture by dragging its corner handles.
    PICTURE_RESIZE = "picture.resize";
    /// Put a picture at a place of its own on the page by dragging it.
    PICTURE_MOVE = "picture.move";
    /// Put a file attachment at a place of its own on the page by dragging it.
    ATTACHMENT_MOVE = "attachment.move";
    /// Open an attached file in its default app.
    ATTACHMENT_OPEN = "attachment.open";
    /// Capture part of the screen and insert it as a picture.
    INSERT_SCREEN_CLIPPING = "insert.screen_clipping";
    /// Insert a link to a web page, file, or another page.
    INSERT_LINK = "insert.link";
    /// Record audio and insert it on the page.
    INSERT_AUDIO = "insert.audio";
    /// Record video and insert it on the page.
    INSERT_VIDEO = "insert.video";
    /// Insert the current date.
    INSERT_DATE = "insert.date";
    /// Insert the current time.
    INSERT_TIME = "insert.time";
    /// Insert the current date and time.
    INSERT_DATE_TIME = "insert.date_time";
    /// Create a page from a template.
    INSERT_PAGE_TEMPLATE = "insert.page_template";
    /// Save the current page as a template of your own.
    INSERT_PAGE_TEMPLATE_SAVE = "insert.page_template_save";
    /// Delete a template of your own.
    INSERT_PAGE_TEMPLATE_DELETE = "insert.page_template_delete";
    /// Choose the template new pages in the current section start from.
    INSERT_PAGE_TEMPLATE_DEFAULT = "insert.page_template_default";
    /// Close the Templates pane.
    INSERT_PAGE_TEMPLATE_CLOSE = "insert.page_template_close";
    /// Insert an equation.
    INSERT_EQUATION = "insert.equation";
    /// Insert a symbol.
    INSERT_SYMBOL = "insert.symbol";

    // Draw tab
    /// Switch to typing and selecting text.
    DRAW_TYPE = "draw.type";
    /// Select ink and objects by drawing around them.
    DRAW_LASSO = "draw.lasso";
    /// Move around the page by dragging.
    DRAW_PAN = "draw.pan";
    /// Let one finger draw instead of pan.
    DRAW_TOUCH = "draw.touch";
    /// Draw with a pen.
    DRAW_PEN = "draw.pen";
    /// Draw with a highlighter.
    DRAW_HIGHLIGHTER = "draw.highlighter";
    /// Erase ink strokes or parts of strokes.
    DRAW_ERASER = "draw.eraser";
    /// Pick up a pen or highlighter from the Draw tab's list.
    DRAW_TOOL_SELECT = "draw.tool_select";
    /// Add a pen or highlighter to the Draw tab's list.
    DRAW_TOOL_ADD = "draw.tool_add";
    /// Remove a pen or highlighter from the Draw tab's list.
    DRAW_TOOL_DELETE = "draw.tool_delete";
    /// Pick the color of a stroke on the page for the current pen.
    DRAW_EYEDROPPER = "draw.eyedropper";
    /// Turn on or off Always Create Pages with Rule Lines.
    DRAW_ALWAYS_RULE_LINES = "draw.always_rule_lines";
    /// Play back how the ink on the page was drawn.
    DRAW_INK_REPLAY = "draw.ink_replay";
    /// Set the color of the current pen.
    DRAW_COLOR = "draw.color";
    /// Set the width of the current pen.
    DRAW_THICKNESS = "draw.thickness";
    /// Add a stroke drawn with the current pen to the page.
    INK_ADD_STROKE = "ink.add_stroke";

    // Table tab (contextual: shown while the caret is in a table, PR 3.4)
    /// Insert a row above the selected cell.
    TABLE_INSERT_ABOVE = "table.insert_above";
    /// Insert a row below the selected cell.
    TABLE_INSERT_BELOW = "table.insert_below";
    /// Insert a column to the left of the selected cell.
    TABLE_INSERT_LEFT = "table.insert_left";
    /// Insert a column to the right of the selected cell.
    TABLE_INSERT_RIGHT = "table.insert_right";
    /// Delete the rows of the selected cells.
    TABLE_DELETE_ROWS = "table.delete_rows";
    /// Delete the columns of the selected cells.
    TABLE_DELETE_COLUMNS = "table.delete_columns";
    /// Delete the table.
    TABLE_DELETE = "table.delete";
    /// Select the cell the caret is in.
    TABLE_SELECT_CELL = "table.select_cell";
    /// Select the row the caret is in.
    TABLE_SELECT_ROW = "table.select_row";
    /// Select the column the caret is in.
    TABLE_SELECT_COLUMN = "table.select_column";
    /// Select the whole table.
    TABLE_SELECT = "table.select";
    /// Turn the header row of the table on or off.
    TABLE_HEADER_ROW = "table.header_row";
    /// Align the text of the selected columns.
    TABLE_ALIGN = "table.align";

    // Text editing in containers (not on the ribbon; keys and clicks send them)
    /// Put the text caret at a position, or extend the selection to it.
    TEXT_SET_CARET = "text.set_caret";
    /// Drop the text caret and selection, as a click on empty page space does.
    TEXT_CLEAR_CARET = "text.clear_caret";
    /// Move the text caret by a character, word, or line, or extend the selection.
    TEXT_MOVE = "text.move";
    /// Type text at the caret, replacing the selection.
    TEXT_INSERT = "text.insert";
    /// Delete backward (Backspace) or forward (Delete) by a character or a word.
    TEXT_DELETE = "text.delete";
    /// Start a new paragraph or list item, or a line break.
    TEXT_ENTER = "text.enter";
    /// Move list items in or out a level.
    TEXT_TAB = "text.tab";
    /// Start a new note container at a point on the page.
    CONTAINER_NEW = "container.new";
    /// Move a note container to a point on the page.
    CONTAINER_MOVE = "container.move";
    /// Change the width of a note container.
    CONTAINER_RESIZE = "container.resize";
    /// Erase ink along a path.
    INK_ERASE = "ink.erase";
    /// Show or hide the ruler for drawing straight lines.
    DRAW_RULER = "draw.ruler";
    /// Draw a shape.
    DRAW_SHAPE = "draw.shape";
    /// Add a shape to the page.
    SHAPE_INSERT = "shape.insert";
    /// Move a shape.
    SHAPE_MOVE = "shape.move";
    /// Change the size of a shape.
    SHAPE_RESIZE = "shape.resize";
    /// Turn a shape.
    SHAPE_ROTATE = "shape.rotate";
    /// Remove a shape from the page.
    SHAPE_DELETE = "shape.delete";
    /// Change the outline color, outline width, or fill of a shape.
    SHAPE_SET_STYLE = "shape.set_style";
    /// Select a shape.
    SHAPE_SELECT = "shape.select";
    /// Turn a pen stroke into the shape it looks like.
    INK_TO_SHAPE = "ink.to_shape";
    /// Start playing the replay.
    REPLAY_PLAY = "replay.play";
    /// Pause the replay.
    REPLAY_PAUSE = "replay.pause";
    /// Go back to the start of the replay.
    REPLAY_REWIND = "replay.rewind";
    /// Go back to the start of the stroke being drawn, or the one before it.
    REPLAY_SKIP_BACK = "replay.skip_back";
    /// Go forward to the start of the next stroke.
    REPLAY_SKIP_FORWARD = "replay.skip_forward";
    /// Go to a time in the replay.
    REPLAY_SEEK = "replay.seek";
    /// Set how fast the replay runs.
    REPLAY_SPEED = "replay.speed";
    /// Let time pass in the replay.
    REPLAY_ADVANCE = "replay.advance";
    /// End the replay.
    REPLAY_CLOSE = "replay.close";
    /// Select the objects inside a lasso loop or a rectangle.
    SELECT_REGION = "select.region";
    /// Select the named objects.
    SELECT_SET = "select.set";
    /// Select nothing.
    SELECT_CLEAR = "select.clear";
    /// Move the selected objects.
    SELECT_MOVE = "select.move";
    /// Delete the selected objects.
    SELECT_DELETE = "select.delete";
    /// Push content beyond a line away, or pull it back.
    SPACE_INSERT = "space.insert";
    /// Move the selection in front of all other objects.
    DRAW_BRING_TO_FRONT = "draw.bring_to_front";
    /// Move the selection one step forward.
    DRAW_BRING_FORWARD = "draw.bring_forward";
    /// Move the selection one step back.
    DRAW_SEND_BACKWARD = "draw.send_backward";
    /// Move the selection behind all other objects.
    DRAW_SEND_TO_BACK = "draw.send_to_back";
    /// Rotate the selection 90 degrees clockwise.
    DRAW_ROTATE_RIGHT = "draw.rotate_right";
    /// Rotate the selection 90 degrees counterclockwise.
    DRAW_ROTATE_LEFT = "draw.rotate_left";
    /// Flip the selection left to right.
    DRAW_FLIP_HORIZONTAL = "draw.flip_horizontal";
    /// Flip the selection top to bottom.
    DRAW_FLIP_VERTICAL = "draw.flip_vertical";
    /// Turn new drawings into clean shapes.
    DRAW_INK_TO_SHAPE = "draw.ink_to_shape";
    /// Convert the selected handwriting to typed text.
    DRAW_INK_TO_TEXT = "draw.ink_to_text";
    /// Convert a handwritten equation to a typed equation.
    DRAW_INK_TO_MATH = "draw.ink_to_math";

    // History tab
    /// Go to the next page with unread changes.
    HISTORY_NEXT_UNREAD = "history.next_unread";
    /// Mark the current page as read.
    HISTORY_MARK_READ = "history.mark_read";
    /// Highlight unread changes in this notebook.
    HISTORY_SHOW_UNREAD = "history.show_unread";
    /// List pages changed recently.
    HISTORY_RECENT_EDITS = "history.recent_edits";
    /// List changes grouped by author.
    HISTORY_FIND_BY_AUTHOR = "history.find_by_author";
    /// Show or hide author initials next to notes.
    HISTORY_HIDE_AUTHORS = "history.hide_authors";
    /// Show earlier versions of the current page.
    HISTORY_PAGE_VERSIONS = "history.page_versions";
    /// Show deleted pages and sections and restore them.
    HISTORY_RECYCLE_BIN = "history.recycle_bin";
    /// Show a version of the current page, read-only.
    HISTORY_VERSIONS_SELECT = "history.versions.select";
    /// Make an earlier version the current page.
    HISTORY_VERSIONS_RESTORE = "history.versions.restore";
    /// Delete an earlier version of the current page.
    HISTORY_VERSIONS_DELETE = "history.versions.delete";
    /// Close the Page Versions pane.
    HISTORY_VERSIONS_CLOSE = "history.versions.close";
    /// Put a deleted page or section back.
    HISTORY_RECYCLE_RESTORE = "history.recycle.restore";
    /// Delete one item from the Recycle Bin for good.
    HISTORY_RECYCLE_DELETE = "history.recycle.delete";
    /// Delete everything in the Recycle Bin for good.
    HISTORY_RECYCLE_EMPTY = "history.recycle.empty";
    /// Drop the Empty Recycle Bin question.
    HISTORY_RECYCLE_CANCEL = "history.recycle.cancel";
    /// Close the Notebook Recycle Bin pane.
    HISTORY_RECYCLE_CLOSE = "history.recycle.close";

    // Review tab
    /// Turn spell checking on or off.
    REVIEW_SPELLING = "review.spelling";
    /// Stop flagging a word until the app closes.
    SPELL_IGNORE = "spell.ignore";
    /// Add a word to the user dictionary.
    SPELL_ADD = "spell.add";
    /// Replace a misspelled word with a suggestion.
    SPELL_REPLACE = "spell.replace";
    /// Find other words with a similar meaning.
    REVIEW_THESAURUS = "review.thesaurus";
    /// Set the proofing language of the selection.
    REVIEW_LANGUAGE = "review.language";
    /// Protect the current section with a password.
    REVIEW_PASSWORD = "review.password";
    /// Lock every password-protected section.
    REVIEW_LOCK_ALL = "review.lock_all";
    /// Take notes linked to what you are viewing.
    REVIEW_LINKED_NOTES = "review.linked_notes";

    // View tab
    /// Show the ribbon and the navigation panes.
    VIEW_NORMAL = "view.normal";
    /// Show only the page.
    VIEW_FULL_PAGE = "view.full_page";
    /// Dock the window to the side of the screen.
    VIEW_DOCK = "view.dock";
    /// Show or hide the notebook, section, and page lists.
    VIEW_NAVIGATION_TOGGLE = "view.navigation.toggle";
    /// Show only the ribbon tab names.
    VIEW_RIBBON_TOGGLE = "view.ribbon.toggle";
    /// Use the classic or the simplified ribbon.
    VIEW_RIBBON_LAYOUT = "view.ribbon.layout";
    /// Always show the ribbon, show only its tabs, or hide it (full-screen mode).
    VIEW_RIBBON_SHOW = "view.ribbon.show";
    /// Set the background color of the page.
    VIEW_PAGE_COLOR = "view.page_color";
    /// Show rule lines or a grid on the page.
    VIEW_RULE_LINES = "view.rule_lines";
    /// Set the color of the rule lines and grid on the current page.
    VIEW_RULE_LINE_COLOR = "view.rule_line_color";
    /// Hide the title, date, and time of the page.
    VIEW_HIDE_TITLE = "view.hide_title";
    /// Set the paper size of the page.
    VIEW_PAPER_SIZE = "view.paper_size";
    /// Snap dragged objects to the rule lines or grid of the page.
    VIEW_SNAP_TO_GRID = "view.snap_to_grid";
    /// Snap dragged objects to nearby objects and show alignment guides.
    VIEW_ALIGNMENT_GUIDES = "view.alignment_guides";
    /// Zoom in on the page.
    VIEW_ZOOM_IN = "view.zoom_in";
    /// Zoom out of the page.
    VIEW_ZOOM_OUT = "view.zoom_out";
    /// Set the zoom level.
    VIEW_ZOOM = "view.zoom";
    /// Zoom to 100 percent.
    VIEW_ZOOM_ACTUAL = "view.zoom_actual";
    /// Zoom so the page fills the window width.
    VIEW_ZOOM_PAGE_WIDTH = "view.zoom_page_width";
    /// Open another window on the same notebook.
    VIEW_NEW_WINDOW = "view.new_window";
    /// Open another window docked to the side of the screen.
    VIEW_NEW_DOCKED_WINDOW = "view.new_docked_window";
    /// Switch to another theme preset.
    VIEW_THEME_SET = "view.theme.set";
    /// Switch between light and dark mode.
    VIEW_MODE_TOGGLE = "view.mode.toggle";
    /// Use light, dark, or the system color mode.
    VIEW_MODE_SET = "view.mode.set";

    // Help tab
    /// Open the help for NoteCraft.
    HELP_HELP = "help.help";
    /// Find ways to get support.
    HELP_SUPPORT = "help.support";
    /// Send feedback about NoteCraft.
    HELP_FEEDBACK = "help.feedback";
    /// Show the training for NoteCraft.
    HELP_TRAINING = "help.training";
    /// Show what changed in this version of NoteCraft.
    HELP_WHATS_NEW = "help.whats_new";

    // Dialogs (agent-drivable UI: every dialog button is a command)
    /// Close the open dialog, as its Close, Cancel, or Esc does.
    DIALOG_CLOSE = "dialog.close";
    /// Press a button of the open dialog, by its button id.
    DIALOG_ANSWER = "dialog.answer";

    // Navigation: the notebook list, the section tabs, and the page list
    /// Show a notebook, at its first section's first page.
    NAV_NOTEBOOK_SELECT = "nav.notebook.select";
    /// Show a section, at its first page.
    NAV_SECTION_SELECT = "nav.section.select";
    /// Show a page.
    NAV_PAGE_SELECT = "nav.page.select";
    /// Add a section to the current notebook.
    SECTION_NEW = "section.new";
    /// Add a page to the current section.
    PAGE_NEW = "page.new";
    /// Rename a page.
    PAGE_RENAME = "page.rename";
    /// Delete a page (it goes to the trash folder of its notebook).
    PAGE_DELETE = "page.delete";
    /// Move a page to another place in its section or to another section.
    PAGE_MOVE = "page.move";
    /// Set how far a page is indented as a subpage.
    PAGE_SET_LEVEL = "page.set_level";
    /// Make a page a subpage of the page above it.
    PAGE_MAKE_SUBPAGE = "page.make_subpage";
    /// Move a subpage up one level.
    PAGE_PROMOTE_SUBPAGE = "page.promote_subpage";
    /// Fold the subpages of a page away in the page list.
    PAGE_COLLAPSE_SUBPAGES = "page.collapse_subpages";
    /// Show the subpages of a page again.
    PAGE_EXPAND_SUBPAGES = "page.expand_subpages";
    /// Add a section group to the current notebook.
    SECTION_GROUP_NEW = "section.group_new";
    /// Rename a section or section group.
    SECTION_RENAME = "section.rename";
    /// Delete a section or section group (it goes to the trash folder of its notebook).
    SECTION_DELETE = "section.delete";
    /// Move a section or section group into a group or to the top level.
    SECTION_MOVE = "section.move";
    /// Set the color of a section or section group.
    SECTION_SET_COLOR = "section.set_color";
    /// Rename a notebook.
    NOTEBOOK_RENAME = "notebook.rename";
    /// Set the color of a notebook.
    NOTEBOOK_SET_COLOR = "notebook.set_color";
    /// Turn the page shown into a plain markdown page, dropping its ink and positions.
    PAGE_CONVERT_TO_MARKDOWN = "page.convert_to_markdown";
    /// Replace a canvas block that did not parse with a fresh one that keeps what could be read.
    PAGE_REPAIR_CANVAS = "page.repair_canvas";
    /// Rewrite a page that is not UTF-8 text as UTF-8, keeping a backup of the original bytes.
    PAGE_CONVERT_ENCODING = "page.convert_encoding";

    // Page links (Phase 2)
    /// Go to the page a link points to; a link to a page that does not exist creates it.
    LINK_FOLLOW = "link.follow";
    /// Open the list of pages to link to, as typing double brackets does.
    LINK_PICKER_OPEN = "link.picker.open";
    /// Put a link to a page from the picker into the text.
    LINK_PICKER_CHOOSE = "link.picker.choose";
    /// Highlight another page in the picker.
    LINK_PICKER_MOVE = "link.picker.move";
    /// Close the picker without inserting a link.
    LINK_PICKER_CLOSE = "link.picker.close";
    /// Turn on or off rewriting page links when a page is renamed or moved in NoteCraft.
    LINKS_UPDATE_ON_RENAME = "links.update_on_rename";
    /// Rewrite the links to a page that was renamed outside NoteCraft.
    LINKS_FIX_AFTER_RENAME = "links.fix_after_rename";
    /// Close the offer to fix links after an outside rename without fixing them.
    LINKS_FIX_DISMISS = "links.fix_dismiss";

    // Links outside the notebook, windows, and the Quick Access Toolbar (Phase 3)
    /// Copy a notecraft:// link to a page, so it can be pasted into a note, a message, or a browser.
    PAGE_COPY_LINK = "page.copy_link";
    /// Open the page a notecraft:// link points to, in any notebook NoteCraft knows.
    LINK_OPEN_URL = "link.open_url";
    /// Turn a pasted notecraft:// link to a page of this notebook into a page link.
    LINKS_CONVERT_PASTED_URL = "links.convert_pasted_url";
    /// Keep a pasted notecraft:// link as the web link it is.
    LINKS_KEEP_PASTED_URL = "links.keep_pasted_url";
    /// Go back to the page shown before this one.
    NAV_BACK = "nav.back";
    /// Go forward again after going back.
    NAV_FORWARD = "nav.forward";
    /// Close one of the extra windows.
    WINDOW_CLOSE = "window.close";
    /// Add a command to the Quick Access Toolbar.
    QAT_ADD = "qat.add";
    /// Remove a command from the Quick Access Toolbar.
    QAT_REMOVE = "qat.remove";
    /// Put the Quick Access Toolbar back to Undo, Redo, and Back.
    QAT_RESET = "qat.reset";
    /// Move an item of the Quick Access Toolbar to another place.
    QAT_MOVE = "qat.move";
    /// Show the Quick Access Toolbar above or below the ribbon.
    QAT_POSITION = "qat.position";

    // Search (Phase 2)
    /// Show the search box, ready to type in.
    SEARCH_OPEN = "search.open";
    /// Show the search box and look in every open notebook.
    SEARCH_ALL = "search.all";
    /// Search for text and show the results.
    SEARCH_RUN = "search.run";
    /// Choose where a search looks: this page, section, section group, notebook, or all notebooks.
    SEARCH_SET_SCOPE = "search.set_scope";
    /// Choose how search results are ordered.
    SEARCH_SET_SORT = "search.set_sort";
    /// Hide the search box and results.
    SEARCH_CLOSE = "search.close";
}

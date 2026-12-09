# NoteCraft string table, en-US. Message ids are stable kebab-case, grouped by area.
# Counts and names are variables; plurals use selectors. Do not build sentences from pieces.

## Self-test of the lookup code (crates/notecraft-i18n)
i18n-test-plain = Plain text
i18n-test-count = { $count ->
    [one] { $count } page
   *[other] { $count } pages
}
i18n-test-name = Open { $name } now

## Ribbon: tabs, groups, buttons, and menu items (ribbon/spec.rs)
ribbon-file-info = Info
ribbon-file-new = New
ribbon-file-open = Open
ribbon-file-save-as = Save As
ribbon-file-print = Print
ribbon-file-export = Export
ribbon-file-close = Close
ribbon-file-options = Options
ribbon-file-about = About
ribbon-home-keep-source-formatting = Keep Source Formatting
ribbon-home-merge-formatting = Merge Formatting
ribbon-home-keep-text-only = Keep Text Only
ribbon-home-paste-as-picture = Paste as Picture
ribbon-home-group-clipboard = Clipboard
ribbon-home-paste = Paste
ribbon-home-cut = Cut
ribbon-home-copy = Copy
ribbon-home-format-painter = Format Painter
ribbon-home-group-basic-text = Basic Text
ribbon-home-font = Font
ribbon-home-font-size = Font Size
ribbon-home-bullets = Bullets
ribbon-home-numbering = Numbering
ribbon-home-decrease-indent = Decrease Indent
ribbon-home-increase-indent = Increase Indent
ribbon-home-clear-all-formatting = Clear All Formatting
ribbon-home-bold = Bold
ribbon-home-italic = Italic
ribbon-home-underline = Underline
ribbon-home-strikethrough = Strikethrough
ribbon-home-subscript = Subscript
ribbon-home-superscript = Superscript
ribbon-home-text-highlight-color = Text Highlight Color
ribbon-home-no-color = No Color
ribbon-home-font-color = Font Color
ribbon-home-automatic = Automatic
ribbon-home-align-left = Align Left
ribbon-home-center = Center
ribbon-home-align-right = Align Right
ribbon-home-heading-1 = Heading 1
ribbon-home-heading-2 = Heading 2
ribbon-home-heading-3 = Heading 3
ribbon-home-heading-4 = Heading 4
ribbon-home-heading-5 = Heading 5
ribbon-home-heading-6 = Heading 6
ribbon-home-page-title = Page Title
ribbon-home-citation = Citation
ribbon-home-quote = Quote
ribbon-home-code = Code
ribbon-home-normal = Normal
ribbon-home-group-styles = Styles
ribbon-home-styles = Styles
ribbon-home-to-do = To Do
ribbon-home-important = Important
ribbon-home-question = Question
ribbon-home-customize-tags = Customize Tags
ribbon-home-remove-tag = Remove Tag
ribbon-home-group-tags = Tags
ribbon-home-tags = Tags
ribbon-home-to-do-tag = To Do Tag
ribbon-home-find-tags = Find Tags
ribbon-home-group-email = Email
ribbon-home-email-page = Email Page
ribbon-home-group-meetings = Meetings
ribbon-home-meeting-details = Meeting Details
ribbon-insert-blank = Blank
ribbon-insert-meeting-notes = Meeting Notes
ribbon-insert-to-do-list = To Do List
ribbon-insert-simple-lecture-notes = Simple Lecture Notes
ribbon-insert-project-overview = Project Overview
ribbon-insert-degree = Degree
ribbon-insert-plus-minus = Plus-Minus
ribbon-insert-multiplication = Multiplication
ribbon-insert-division = Division
ribbon-insert-pi = Pi
ribbon-insert-euro = Euro
ribbon-insert-copyright = Copyright
ribbon-insert-check-mark = Check Mark
ribbon-insert-group-insert = Insert
ribbon-insert-insert-space = Insert Space
ribbon-insert-group-tables = Tables
ribbon-insert-table = Table
ribbon-insert-group-files = Files
ribbon-insert-file-printout = File Printout
ribbon-insert-file-attachment = File Attachment
ribbon-insert-group-images = Images
ribbon-insert-pictures = Pictures
ribbon-insert-screen-clipping = Screen Clipping
ribbon-insert-group-links = Links
ribbon-insert-link = Link
ribbon-insert-group-recording = Recording
ribbon-insert-record-audio = Record Audio
ribbon-insert-record-video = Record Video
ribbon-insert-group-time-stamp = Time Stamp
ribbon-insert-date = Date
ribbon-insert-time = Time
ribbon-insert-date-and-time = Date & Time
ribbon-insert-group-pages = Pages
ribbon-insert-page-templates = Page Templates
ribbon-insert-group-symbols = Symbols
ribbon-insert-equation = Equation
ribbon-insert-symbol = Symbol
ribbon-draw-stroke-eraser = Stroke Eraser
ribbon-draw-small-eraser = Small Eraser
ribbon-draw-medium-eraser = Medium Eraser
ribbon-draw-large-eraser = Large Eraser
ribbon-draw-line = Line
ribbon-draw-arrow = Arrow
ribbon-draw-double-arrow = Double Arrow
ribbon-draw-rectangle = Rectangle
ribbon-draw-rounded-rectangle = Rounded Rectangle
ribbon-draw-ellipse = Ellipse
ribbon-draw-triangle = Triangle
ribbon-draw-right-triangle = Right Triangle
ribbon-draw-diamond = Diamond
ribbon-draw-pentagon = Pentagon
ribbon-draw-hexagon = Hexagon
ribbon-draw-parallelogram = Parallelogram
ribbon-draw-trapezoid = Trapezoid
ribbon-draw-star = Star
ribbon-draw-cloud = Cloud
ribbon-draw-axes = Axes
ribbon-draw-no-fill = No Fill
ribbon-draw-pen = Pen
ribbon-draw-highlighter = Highlighter
ribbon-draw-pencil = Pencil
ribbon-draw-rainbow-pen = Rainbow Pen
ribbon-draw-galaxy-pen = Galaxy Pen
ribbon-draw-lava-pen = Lava Pen
ribbon-draw-ocean-pen = Ocean Pen
ribbon-draw-gold-pen = Gold Pen
ribbon-draw-silver-pen = Silver Pen
ribbon-draw-bronze-pen = Bronze Pen
ribbon-draw-rose-gold-pen = Rose Gold Pen
ribbon-draw-automatic = Automatic
ribbon-draw-no-color = No Color
ribbon-draw-bring-to-front = Bring to Front
ribbon-draw-bring-forward = Bring Forward
ribbon-draw-send-backward = Send Backward
ribbon-draw-send-to-back = Send to Back
ribbon-draw-group-undo = Undo
ribbon-draw-undo = Undo
ribbon-draw-redo = Redo
ribbon-draw-group-selection = Selection
ribbon-draw-select = Select
ribbon-draw-lasso-select = Lasso Select
ribbon-draw-arrange = Arrange
ribbon-draw-group-drawing-tools = Drawing Tools
ribbon-draw-eraser = Eraser
ribbon-draw-add = Add
ribbon-draw-group-input-mode = Input Mode
ribbon-draw-panning-hand = Panning Hand
ribbon-draw-draw-with-touch = Draw with Touch
ribbon-draw-group-stencils = Stencils
ribbon-draw-ruler = Ruler
ribbon-draw-group-edit = Edit
ribbon-draw-insert-space = Insert Space
ribbon-draw-format-background = Format Background
ribbon-draw-group-shapes = Shapes
ribbon-draw-shapes = Shapes
ribbon-draw-ink-to-shape = Ink to Shape
ribbon-draw-group-text = Text
ribbon-draw-ink-to-text = Ink to Text
ribbon-draw-group-math = Math
ribbon-draw-ink-to-math = Ink to Math
ribbon-draw-group-replay = Replay
ribbon-draw-ink-replay = Ink Replay
ribbon-draw-group-mode = Mode
ribbon-draw-full-page-view = Full Page View
ribbon-draw-group-help = Help
ribbon-draw-ink-help = Ink Help
ribbon-history-group-unread = Unread
ribbon-history-next-unread = Next Unread
ribbon-history-mark-as-read = Mark as Read
ribbon-history-show-unread-changes = Show Unread Changes
ribbon-history-group-authors = Authors
ribbon-history-find-by-author = Find by Author
ribbon-history-hide-authors = Hide Authors
ribbon-history-group-history = History
ribbon-history-page-versions = Page Versions
ribbon-history-notebook-recycle-bin = Notebook Recycle Bin
ribbon-history-recent-edits = Recent Edits
ribbon-review-group-spelling = Spelling
ribbon-review-spelling = Spelling
ribbon-review-thesaurus = Thesaurus
ribbon-review-group-language = Language
ribbon-review-language = Language
ribbon-review-group-section = Section
ribbon-review-password = Password
ribbon-review-lock-all = Lock All
ribbon-review-group-notes = Notes
ribbon-review-linked-notes = Linked Notes
ribbon-table-select-cell = Select Cell
ribbon-table-select-row = Select Row
ribbon-table-select-column = Select Column
ribbon-table-select-table = Select Table
ribbon-table-delete-columns = Delete Columns
ribbon-table-delete-rows = Delete Rows
ribbon-table-delete-table = Delete Table
ribbon-table-group-table = Table
ribbon-table-select = Select
ribbon-table-header-row = Header Row
ribbon-table-group-rows-and-columns = Rows & Columns
ribbon-table-delete = Delete
ribbon-table-insert-above = Insert Above
ribbon-table-insert-below = Insert Below
ribbon-table-insert-left = Insert Left
ribbon-table-insert-right = Insert Right
ribbon-table-group-alignment = Alignment
ribbon-table-align-left = Align Left
ribbon-table-align-center = Align Center
ribbon-table-align-right = Align Right
ribbon-view-none = None
ribbon-view-narrow-ruled = Narrow Ruled
ribbon-view-college-ruled = College Ruled
ribbon-view-standard-ruled = Standard Ruled
ribbon-view-wide-ruled = Wide Ruled
ribbon-view-small-grid = Small Grid
ribbon-view-medium-grid = Medium Grid
ribbon-view-large-grid = Large Grid
ribbon-view-very-large-grid = Very Large Grid
ribbon-view-dotted = Dotted
ribbon-view-auto = Auto
ribbon-view-light = Light
ribbon-view-dark = Dark
ribbon-view-use-system-setting = Use System Setting
ribbon-view-group-views = Views
ribbon-view-normal-view = Normal View
ribbon-view-full-page-view = Full Page View
ribbon-view-dock-to-desktop = Dock to Desktop
ribbon-view-navigation-panes = Navigation Panes
ribbon-view-group-page-setup = Page Setup
ribbon-view-page-color = Page Color
ribbon-view-no-color = No Color
ribbon-view-rule-lines = Rule Lines
ribbon-view-hide-page-title = Hide Page Title
ribbon-view-paper-size = Paper Size
ribbon-view-group-zoom = Zoom
ribbon-view-zoom-out = Zoom Out
ribbon-view-zoom-in = Zoom In
ribbon-view-zoom = Zoom
ribbon-view-100 = 100%
ribbon-view-page-width = Page Width
ribbon-view-group-snap = Snap
ribbon-view-snap-to-grid = Snap to Grid
ribbon-view-alignment-guides = Alignment Guides
ribbon-view-group-window = Window
ribbon-view-new-window = New Window
ribbon-view-new-docked-window = New Docked Window
ribbon-view-group-theme = Theme
ribbon-view-theme = Theme
ribbon-view-dark-mode = Dark Mode
ribbon-help-group-help = Help
ribbon-help-help = Help
ribbon-help-support = Support
ribbon-help-feedback = Feedback
ribbon-help-show-training = Show Training
ribbon-help-whats-new = What's New
ribbon-tab-file = File
ribbon-tab-home = Home
ribbon-tab-insert = Insert
ribbon-tab-draw = Draw
ribbon-tab-history = History
ribbon-tab-review = Review
ribbon-tab-view = View
ribbon-tab-help = Help
ribbon-tab-table-layout = Table Layout

## Command labels and tooltips (ui-egui src/i18n.rs; kept equal to the engine CommandSpec text by a test)
cmd-attachment-move-label = Move File
cmd-attachment-move-desc = Put a file attachment where you drag it on the page.
cmd-attachment-open-label = Open Attachment
cmd-attachment-open-desc = Open an attached file in its default app.
cmd-container-move-label = Move Container
cmd-container-move-desc = Move a note container to a point on the page.
cmd-container-new-label = New Container
cmd-container-new-desc = Start a new note container at a point on the page.
cmd-container-resize-label = Resize Container
cmd-container-resize-desc = Change the width of a note container.
cmd-dialog-answer-label = Answer Dialog
cmd-dialog-answer-desc = Press a button of the open dialog, by its button id.
cmd-dialog-close-label = Close Dialog
cmd-dialog-close-desc = Close the open dialog, as its Close, Cancel, or Esc does.
cmd-draw-always-rule-lines-label = Always Create Pages with Rule Lines
cmd-draw-always-rule-lines-desc = Start every new page with rule lines, as set here or in the Rule Lines menu.
cmd-draw-bring-forward-label = Bring Forward
cmd-draw-bring-forward-desc = Move the selection one step forward.
cmd-draw-bring-to-front-label = Bring to Front
cmd-draw-bring-to-front-desc = Move the selection in front of all other objects.
cmd-draw-color-label = Color
cmd-draw-color-desc = Set the color of the current pen or highlighter.
cmd-draw-eraser-label = Eraser
cmd-draw-eraser-desc = Erase ink strokes or parts of strokes.
cmd-draw-eyedropper-label = Eyedropper
cmd-draw-eyedropper-desc = Take the color of the ink at a point on the page for the current pen.
cmd-draw-flip-horizontal-label = Flip Horizontal
cmd-draw-flip-horizontal-desc = Flip the selection left to right.
cmd-draw-flip-vertical-label = Flip Vertical
cmd-draw-flip-vertical-desc = Flip the selection top to bottom.
cmd-draw-highlighter-label = Highlighter
cmd-draw-highlighter-desc = Draw with a highlighter.
cmd-draw-ink-replay-label = Ink Replay
cmd-draw-ink-replay-desc = Play back how the ink on the page was drawn.
cmd-draw-ink-to-math-label = Ink to Math
cmd-draw-ink-to-math-desc = Convert a handwritten equation to a typed equation.
cmd-draw-ink-to-shape-label = Ink to Shape
cmd-draw-ink-to-shape-desc = Turn new drawings into clean shapes.
cmd-draw-ink-to-text-label = Ink to Text
cmd-draw-ink-to-text-desc = Convert the selected handwriting to typed text.
cmd-draw-lasso-label = Lasso Select
cmd-draw-lasso-desc = Select ink and objects by drawing around them.
cmd-draw-pan-label = Panning Hand
cmd-draw-pan-desc = Move around the page by dragging.
cmd-draw-pen-label = Pen
cmd-draw-pen-desc = Draw with a pen.
cmd-draw-rotate-left-label = Rotate Left 90
cmd-draw-rotate-left-desc = Rotate the selection 90 degrees counterclockwise.
cmd-draw-rotate-right-label = Rotate Right 90
cmd-draw-rotate-right-desc = Rotate the selection 90 degrees clockwise.
cmd-draw-ruler-label = Ruler
cmd-draw-ruler-desc = Show or hide the ruler for drawing straight lines.
cmd-draw-send-backward-label = Send Backward
cmd-draw-send-backward-desc = Move the selection one step back.
cmd-draw-send-to-back-label = Send to Back
cmd-draw-send-to-back-desc = Move the selection behind all other objects.
cmd-draw-shape-label = Shapes
cmd-draw-shape-desc = Draw a shape.
cmd-draw-thickness-label = Thickness
cmd-draw-thickness-desc = Set the width of the current pen.
cmd-draw-tool-add-label = Add Pen
cmd-draw-tool-add-desc = Add a pen or highlighter to the Draw tab's list and pick it up.
cmd-draw-tool-delete-label = Delete Tool
cmd-draw-tool-delete-desc = Remove a pen or highlighter from the Draw tab's list.
cmd-draw-tool-select-label = Pick Up Tool
cmd-draw-tool-select-desc = Pick up a pen or highlighter from the Draw tab's list.
cmd-draw-touch-label = Draw with Touch
cmd-draw-touch-desc = Let one finger draw with the current tool instead of panning the page.
cmd-draw-type-label = Type
cmd-draw-type-desc = Switch to typing and selecting text.
cmd-edit-copy-label = Copy
cmd-edit-copy-desc = Copy the selection to the clipboard.
cmd-edit-cut-label = Cut
cmd-edit-cut-desc = Move the selection to the clipboard.
cmd-edit-delete-label = Delete
cmd-edit-delete-desc = Delete the selection.
cmd-edit-find-label = Find on Page
cmd-edit-find-desc = Find text on the current page.
cmd-edit-find-close-label = Close Find
cmd-edit-find-close-desc = Close the find bar.
cmd-edit-find-next-label = Find Next
cmd-edit-find-next-desc = Go to the next match on the current page.
cmd-edit-find-previous-label = Find Previous
cmd-edit-find-previous-desc = Go to the previous match on the current page.
cmd-edit-find-set-query-label = Find Text
cmd-edit-find-set-query-desc = Change the text to find on the current page.
cmd-edit-format-painter-label = Format Painter
cmd-edit-format-painter-desc = Copy formatting from the selection and apply it to the next text you select.
cmd-edit-paste-label = Paste
cmd-edit-paste-desc = Paste from the clipboard.
cmd-edit-paste-keep-formatting-label = Keep Source Formatting
cmd-edit-paste-keep-formatting-desc = Paste and keep the formatting of the copied content.
cmd-edit-paste-merge-formatting-label = Merge Formatting
cmd-edit-paste-merge-formatting-desc = Paste and match the formatting around the cursor.
cmd-edit-paste-picture-label = Paste as Picture
cmd-edit-paste-picture-desc = Paste the clipboard content as a picture.
cmd-edit-paste-text-only-label = Keep Text Only
cmd-edit-paste-text-only-desc = Paste plain text without formatting.
cmd-edit-redo-label = Redo
cmd-edit-redo-desc = Redo the last undone change.
cmd-edit-select-all-label = Select All
cmd-edit-select-all-desc = Select everything in the current container, then on the page.
cmd-edit-undo-label = Undo
cmd-edit-undo-desc = Undo the last change.
cmd-email-page-label = Email Page
cmd-email-page-desc = Send the current page as an email.
cmd-file-about-label = About NoteCraft
cmd-file-about-desc = Show the version, build, and licenses.
cmd-file-close-notebook-label = Close Notebook
cmd-file-close-notebook-desc = Close the current notebook. Its folder and files stay where they are.
cmd-file-copy-about-info-label = Copy About Info
cmd-file-copy-about-info-desc = Copy the version, build, and system details to the clipboard for a bug report.
cmd-file-discard-unsaved-label = Discard Unsaved Changes
cmd-file-discard-unsaved-desc = Throw away the unsaved text found from the last session.
cmd-file-export-label = Export
cmd-file-export-desc = Export a page, section, or notebook to PDF, HTML, or a zip file.
cmd-file-export-html-label = Export to HTML
cmd-file-export-html-desc = Save the page or section shown as one self-contained HTML file.
cmd-file-export-pdf-label = Export to PDF
cmd-file-export-pdf-desc = Save the page or section shown as a PDF file.
cmd-file-export-zip-label = Export Notebook as Zip
cmd-file-export-zip-desc = Save the notebook folder as a zip file, without its search index.
cmd-file-export-onenote-section-label = Export Section as OneNote Section
cmd-file-export-onenote-section-desc = Save the section shown as a OneNote section file (.one), with a report of what OneNote's format could not express.
cmd-file-export-onenote-package-label = Export Notebook as OneNote Package
cmd-file-export-onenote-package-desc = Save the notebook as a OneNote package (.onepkg), with a report of what OneNote's format could not express.
cmd-file-export-onenote-notebook-label = Export Notebook as OneNote Folder
cmd-file-export-onenote-notebook-desc = Save the notebook as a folder of OneNote files (.onetoc2 and .one) that OneNote can open.
cmd-file-export-markdown-label = Export to Markdown
cmd-file-export-markdown-desc = Save the page, section, or notebook shown as Markdown, with a report of what Markdown has no form for. The notebook stays as it is.
cmd-file-save-as-markdown-label = Save As Markdown
cmd-file-save-as-markdown-desc = Write the notebook as a Markdown notebook folder and open it in place of this one. The original notebook is kept.
cmd-file-save-as-label = Save As
cmd-file-save-as-desc = Save a copy of the notebook or section as a Markdown folder or in OneNote format. The notebook shown stays as it is.
cmd-file-sync-onenote-label = Save to OneNote Format Now
cmd-file-sync-onenote-desc = Write the unsaved pages of a notebook stored in OneNote format to its files without waiting for the timer.
cmd-notebook-convert-label = Convert Notebook Format
cmd-notebook-convert-desc = Switch the notebook between the Markdown folder and OneNote format, with a backup and a conversion report.
cmd-notebook-format-label = Notebook Format
cmd-notebook-format-desc = Report how the notebook shown is stored: Markdown folder or OneNote format.
cmd-notebook-onenote-confirm-save-label = Save in OneNote Format Anyway
cmd-notebook-onenote-confirm-save-desc = Save a page in OneNote format although the format cannot keep everything on it.
cmd-notebook-onenote-cancel-save-label = Keep Editing
cmd-notebook-onenote-cancel-save-desc = Do not save a page in OneNote format yet.
cmd-file-import-onenote-label = Import OneNote File
cmd-file-import-onenote-desc = Convert a OneNote file (.one, .onetoc2, or .onepkg) into a new notebook, with a report page of anything left out.
cmd-file-info-label = Info
cmd-file-info-desc = Show the open notebooks and where they are stored.
cmd-file-keep-my-version-label = Keep My Version
cmd-file-keep-my-version-desc = Keep the text on the page when the file also changed outside NoteCraft.
cmd-file-new-notebook-label = New Notebook
cmd-file-new-notebook-desc = Create a notebook in a folder you choose.
cmd-file-notebook-properties-label = Notebook Properties
cmd-file-notebook-properties-desc = Show a notebook's name, color, folder, and storage format. The app opens the Notebook Properties dialog, where the name and color can be changed and the storage format switched.
cmd-file-notebook-open-folder-label = Open Notebook Folder
cmd-file-notebook-open-folder-desc = Show the notebook's folder in the file manager. The app opens the folder; the command reports its path.
cmd-file-open-label = Open File
cmd-file-open-desc = Open a .md or .notecraft page file.
cmd-file-open-notebook-label = Open Notebook
cmd-file-open-notebook-desc = Open a notebook folder.
cmd-file-options-label = Options
cmd-file-options-desc = Open the NoteCraft settings.
cmd-file-print-label = Print
cmd-file-print-desc = Print the page or pages shown. The app opens the print dialog when no printer or path is given.
cmd-file-print-preview-label = Print Preview
cmd-file-print-preview-desc = Preview pages before printing them. The app opens the print dialog; with arguments this reports the pages and sheets a print would take.
cmd-file-recent-clear-label = Clear Recent
cmd-file-recent-clear-desc = Remove every notebook and page from the recent list.
cmd-file-recent-remove-label = Remove from Recent
cmd-file-recent-remove-desc = Remove one notebook or page from the recent list.
cmd-file-restore-unsaved-label = Restore Unsaved Changes
cmd-file-restore-unsaved-desc = Put back the unsaved text found from the last session.
cmd-file-use-outside-version-label = Use Outside Version
cmd-file-use-outside-version-desc = Replace the text on the page with the version changed outside NoteCraft.
cmd-format-align-center-label = Center
cmd-format-align-center-desc = Center the paragraph.
cmd-format-align-left-label = Align Left
cmd-format-align-left-desc = Align the paragraph to the left.
cmd-format-align-right-label = Align Right
cmd-format-align-right-desc = Align the paragraph to the right.
cmd-format-bold-label = Bold
cmd-format-bold-desc = Make the selection bold.
cmd-format-bullets-label = Bullets
cmd-format-bullets-desc = Start or remove a bulleted list.
cmd-format-clear-label = Clear All Formatting
cmd-format-clear-desc = Remove all formatting from the selection.
cmd-format-font-color-label = Font Color
cmd-format-font-color-desc = Set the text color of the selection.
cmd-format-font-family-label = Font
cmd-format-font-family-desc = Set the font family of the selection.
cmd-format-font-size-label = Font Size
cmd-format-font-size-desc = Set the font size of the selection.
cmd-format-highlight-label = Text Highlight Color
cmd-format-highlight-desc = Highlight the selection with a color.
cmd-format-indent-label = Increase Indent
cmd-format-indent-desc = Move the paragraph one level right.
cmd-format-italic-label = Italic
cmd-format-italic-desc = Make the selection italic.
cmd-format-numbering-label = Numbering
cmd-format-numbering-desc = Start or remove a numbered list.
cmd-format-outdent-label = Decrease Indent
cmd-format-outdent-desc = Move the paragraph one level left.
cmd-format-strikethrough-label = Strikethrough
cmd-format-strikethrough-desc = Draw a line through the selection.
cmd-format-subscript-label = Subscript
cmd-format-subscript-desc = Make the selection subscript.
cmd-format-superscript-label = Superscript
cmd-format-superscript-desc = Make the selection superscript.
cmd-format-underline-label = Underline
cmd-format-underline-desc = Underline the selection.
cmd-help-feedback-label = Feedback
cmd-help-feedback-desc = Send feedback about NoteCraft.
cmd-help-help-label = Help
cmd-help-help-desc = Open the help for NoteCraft.
cmd-help-support-label = Support
cmd-help-support-desc = Find ways to get support for NoteCraft.
cmd-help-training-label = Show Training
cmd-help-training-desc = Show the training for NoteCraft.
cmd-help-whats-new-label = What's New
cmd-help-whats-new-desc = Show what changed in this version of NoteCraft.
cmd-history-find-by-author-label = Find by Author
cmd-history-find-by-author-desc = List changes grouped by author.
cmd-history-hide-authors-label = Hide Authors
cmd-history-hide-authors-desc = Show or hide author initials next to notes.
cmd-history-mark-read-label = Mark as Read
cmd-history-mark-read-desc = Mark the current page as read.
cmd-history-next-unread-label = Next Unread
cmd-history-next-unread-desc = Go to the next page with unread changes.
cmd-history-page-versions-label = Page Versions
cmd-history-page-versions-desc = Show earlier versions of the current page.
cmd-history-recent-edits-label = Recent Edits
cmd-history-recent-edits-desc = List pages changed recently.
cmd-history-recycle-cancel-label = Keep Recycle Bin
cmd-history-recycle-cancel-desc = Drop the Empty Recycle Bin question.
cmd-history-recycle-close-label = Close Recycle Bin
cmd-history-recycle-close-desc = Close the Notebook Recycle Bin pane.
cmd-history-recycle-delete-label = Delete Permanently
cmd-history-recycle-delete-desc = Delete one page or section from the Recycle Bin for good.
cmd-history-recycle-empty-label = Empty Recycle Bin
cmd-history-recycle-empty-desc = Delete everything in the Recycle Bin for good, after asking.
cmd-history-recycle-restore-label = Restore
cmd-history-recycle-restore-desc = Put a deleted page or section back where it was.
cmd-history-recycle-bin-label = Notebook Recycle Bin
cmd-history-recycle-bin-desc = Show deleted pages and sections and restore them.
cmd-history-show-unread-label = Show Unread Changes
cmd-history-show-unread-desc = Highlight unread changes in this notebook.
cmd-history-versions-close-label = Close Page Versions
cmd-history-versions-close-desc = Close the Page Versions pane.
cmd-history-versions-delete-label = Delete Version
cmd-history-versions-delete-desc = Delete an earlier version of the current page.
cmd-history-versions-restore-label = Restore Version
cmd-history-versions-restore-desc = Make an earlier version the current page. The text now on the page is kept as a version.
cmd-history-versions-select-label = Show Version
cmd-history-versions-select-desc = Show an earlier version of the current page, read-only.
cmd-ink-add-stroke-label = Add Stroke
cmd-ink-add-stroke-desc = Add a stroke drawn with the current pen to the page.
cmd-ink-erase-label = Erase Ink
cmd-ink-erase-desc = Erase ink along a path: whole strokes or only the part under the eraser.
cmd-ink-to-shape-label = Convert Stroke to Shape
cmd-ink-to-shape-desc = Turn a pen stroke into the shape it looks like.
cmd-insert-audio-label = Record Audio
cmd-insert-audio-desc = Record audio and insert it on the page.
cmd-insert-date-label = Date
cmd-insert-date-desc = Insert the current date.
cmd-insert-date-time-label = Date & Time
cmd-insert-date-time-desc = Insert the current date and time.
cmd-insert-equation-label = Equation
cmd-insert-equation-desc = Insert an equation.
cmd-insert-file-attachment-label = File Attachment
cmd-insert-file-attachment-desc = Attach a file to the page as an icon.
cmd-insert-file-printout-label = File Printout
cmd-insert-file-printout-desc = Attach a PDF and insert its pages as pictures.
cmd-insert-link-label = Link
cmd-insert-link-desc = Insert a link to a web page, file, or another page.
cmd-insert-page-template-label = Page Templates
cmd-insert-page-template-desc = Create a page from a template.
cmd-insert-page-template-close-label = Close Page Templates
cmd-insert-page-template-close-desc = Close the Page Templates pane.
cmd-insert-page-template-default-label = Default Template for New Pages
cmd-insert-page-template-default-desc = Choose the template new pages in the current section start from.
cmd-insert-page-template-delete-label = Delete Template
cmd-insert-page-template-delete-desc = Delete a template of your own.
cmd-insert-page-template-save-label = Save Current Page as a Template
cmd-insert-page-template-save-desc = Keep the text of the current page as a template of your own.
cmd-insert-picture-label = Pictures
cmd-insert-picture-desc = Insert a picture from a file.
cmd-insert-screen-clipping-label = Screen Clipping
cmd-insert-screen-clipping-desc = Capture part of the screen and insert it as a picture.
cmd-insert-space-label = Insert Space
cmd-insert-space-desc = Pick up the Insert Space tool: drag a line on the page to push content below or right of it away, or pull it back.
cmd-insert-symbol-label = Symbol
cmd-insert-symbol-desc = Insert a symbol.
cmd-insert-table-label = Table
cmd-insert-table-desc = Insert a table.
cmd-insert-time-label = Time
cmd-insert-time-desc = Insert the current time.
cmd-insert-video-label = Record Video
cmd-insert-video-desc = Record video and insert it on the page.
cmd-link-follow-label = Open Linked Page
cmd-link-follow-desc = Go to the page a link points to. A link to a page that does not exist adds the page to the current section.
cmd-link-open-url-label = Open Link
cmd-link-open-url-desc = Open the page a notecraft:// link points to, in any notebook NoteCraft knows.
cmd-link-picker-choose-label = Insert Page Link
cmd-link-picker-choose-desc = Put a link to a page from the page list into the text.
cmd-link-picker-close-label = Close Page List
cmd-link-picker-close-desc = Close the page list without inserting a link.
cmd-link-picker-move-label = Move in Page List
cmd-link-picker-move-desc = Highlight another page in the page list.
cmd-link-picker-open-label = Link to Page
cmd-link-picker-open-desc = Open the list of pages to link to, as typing double brackets does.
cmd-links-convert-pasted-url-label = Convert to Page Link
cmd-links-convert-pasted-url-desc = Turn the pasted notecraft:// link into a page link written with double brackets.
cmd-links-fix-after-rename-label = Update Links
cmd-links-fix-after-rename-desc = Rewrite the links to a page that was renamed outside NoteCraft.
cmd-links-fix-dismiss-label = Not Now
cmd-links-fix-dismiss-desc = Close the offer to update links after a rename made outside NoteCraft.
cmd-links-keep-pasted-url-label = Keep as Link
cmd-links-keep-pasted-url-desc = Keep the pasted notecraft:// link as it is.
cmd-links-update-on-rename-label = Update Links When Pages Are Renamed
cmd-links-update-on-rename-desc = Rewrite page links when a page is renamed or moved in NoteCraft so they keep working.
cmd-meeting-details-label = Meeting Details
cmd-meeting-details-desc = Insert the details of a meeting on the page.
cmd-nav-back-label = Back
cmd-nav-back-desc = Go back to the page shown before this one.
cmd-nav-forward-label = Forward
cmd-nav-forward-desc = Go forward again after going back.
cmd-nav-notebook-select-label = Select Notebook
cmd-nav-notebook-select-desc = Show a notebook, at its first section's first page.
cmd-nav-page-select-label = Select Page
cmd-nav-page-select-desc = Show a page.
cmd-nav-section-select-label = Select Section
cmd-nav-section-select-desc = Show a section, at its first page.
cmd-notebook-rename-label = Rename Notebook
cmd-notebook-rename-desc = Rename a notebook. Its folder keeps its name.
cmd-notebook-set-color-label = Notebook Color
cmd-notebook-set-color-desc = Set the color of a notebook.
cmd-page-collapse-subpages-label = Collapse Subpages
cmd-page-collapse-subpages-desc = Fold the subpages of a page away in the page list.
cmd-page-convert-encoding-label = Convert to UTF-8
cmd-page-convert-encoding-desc = Rewrite a page that is not saved as UTF-8 text as UTF-8 so it can be edited. The original file is kept in the notebook history folder. Not undoable.
cmd-page-convert-to-markdown-label = Convert to Markdown
cmd-page-convert-to-markdown-desc = Turn the page into a plain markdown page. Ink and note positions are removed.
cmd-page-copy-link-label = Copy Link to Page
cmd-page-copy-link-desc = Copy a notecraft:// link to the page. The page gets an id first if it has none.
cmd-page-delete-label = Delete Page
cmd-page-delete-desc = Delete a page. It goes to the trash folder of its notebook.
cmd-page-expand-subpages-label = Expand Subpages
cmd-page-expand-subpages-desc = Show the subpages of a page in the page list again.
cmd-page-make-subpage-label = Make Subpage
cmd-page-make-subpage-desc = Make a page a subpage of the page above it.
cmd-page-move-label = Move Page
cmd-page-move-desc = Move a page to another place in its section or to another section.
cmd-page-new-label = Add Page
cmd-page-new-desc = Add a page to the current section.
cmd-page-promote-subpage-label = Promote Subpage
cmd-page-promote-subpage-desc = Move a subpage up one level.
cmd-page-rename-label = Rename Page
cmd-page-rename-desc = Rename a page.
cmd-page-repair-canvas-label = Repair Page Layout
cmd-page-repair-canvas-desc = Replace the unreadable ink and layout data of the page with a fresh block that keeps what could be read. The old file is kept in the notebook history folder.
cmd-page-set-level-label = Set Page Level
cmd-page-set-level-desc = Set how far a page is indented as a subpage.
cmd-picture-move-label = Move Picture
cmd-picture-move-desc = Put a picture where you drag it on the page.
cmd-picture-resize-label = Resize Picture
cmd-picture-resize-desc = Set the display width of a picture; the height follows its proportions.
cmd-qat-add-label = Add to Quick Access Toolbar
cmd-qat-add-desc = Put a command on the Quick Access Toolbar above the ribbon.
cmd-qat-remove-label = Remove from Quick Access Toolbar
cmd-qat-remove-desc = Take a command off the Quick Access Toolbar.
cmd-qat-reset-label = Reset Quick Access Toolbar
cmd-qat-reset-desc = Put the Quick Access Toolbar back to Undo, Redo, and Back.
cmd-qat-move-label = Move on Quick Access Toolbar
cmd-qat-move-desc = Move a command of the Quick Access Toolbar to another place.
cmd-qat-position-label = Quick Access Toolbar Position
cmd-qat-position-desc = Show the Quick Access Toolbar above or below the ribbon.
cmd-replay-advance-label = Advance Replay
cmd-replay-advance-desc = Let time pass in the ink replay.
cmd-replay-close-label = Close Replay
cmd-replay-close-desc = End the ink replay.
cmd-replay-pause-label = Pause
cmd-replay-pause-desc = Pause the ink replay.
cmd-replay-play-label = Play
cmd-replay-play-desc = Play the ink replay.
cmd-replay-rewind-label = Rewind
cmd-replay-rewind-desc = Go back to the start of the ink replay.
cmd-replay-seek-label = Seek Replay
cmd-replay-seek-desc = Go to a time in the ink replay.
cmd-replay-skip-back-label = Skip Back
cmd-replay-skip-back-desc = Go back to the start of the stroke being drawn, or the one before it.
cmd-replay-skip-forward-label = Skip Forward
cmd-replay-skip-forward-desc = Go forward to the start of the next stroke.
cmd-replay-speed-label = Replay Speed
cmd-replay-speed-desc = Set how fast the ink replay plays.
cmd-review-language-label = Language
cmd-review-language-desc = Set the proofing language of the selection.
cmd-review-linked-notes-label = Linked Notes
cmd-review-linked-notes-desc = Take notes linked to what you are viewing.
cmd-review-lock-all-label = Lock All
cmd-review-lock-all-desc = Lock every password-protected section.
cmd-review-password-label = Password
cmd-review-password-desc = Protect the current section with a password.
cmd-review-spelling-label = Spelling
cmd-review-spelling-desc = Underline misspelled words as you type, or stop underlining them.
cmd-review-thesaurus-label = Thesaurus
cmd-review-thesaurus-desc = Find other words with a similar meaning.
cmd-search-all-label = Search All Notebooks
cmd-search-all-desc = Show the search box and look in every open notebook.
cmd-search-close-label = Close Search
cmd-search-close-desc = Hide the search box and results.
cmd-search-open-label = Search
cmd-search-open-desc = Show the search box and results.
cmd-search-run-label = Run Search
cmd-search-run-desc = Search page titles and text and show the results.
cmd-search-set-scope-label = Search Scope
cmd-search-set-scope-desc = Choose where a search looks.
cmd-search-set-sort-label = Sort Search Results
cmd-search-set-sort-desc = Choose how search results are ordered.
cmd-section-delete-label = Delete Section
cmd-section-delete-desc = Delete a section or section group. It goes to the trash folder of its notebook.
cmd-section-group-new-label = New Section Group
cmd-section-group-new-desc = Add a section group to the current notebook.
cmd-section-move-label = Move Section
cmd-section-move-desc = Move a section or section group into a group or to the top level.
cmd-section-new-label = New Section
cmd-section-new-desc = Add a section to the current notebook.
cmd-section-rename-label = Rename Section
cmd-section-rename-desc = Rename a section or section group.
cmd-section-set-color-label = Section Color
cmd-section-set-color-desc = Set the color of a section or section group.
cmd-select-clear-label = Select Nothing
cmd-select-clear-desc = Clear the selection.
cmd-select-delete-label = Delete Selection
cmd-select-delete-desc = Delete the selected objects.
cmd-select-move-label = Move Selection
cmd-select-move-desc = Move the selected objects.
cmd-select-region-label = Select Region
cmd-select-region-desc = Select the objects inside a lasso loop or a rectangle.
cmd-select-set-label = Select Objects
cmd-select-set-desc = Select the named objects.
cmd-shape-delete-label = Delete Shape
cmd-shape-delete-desc = Remove a shape from the page.
cmd-shape-insert-label = Add Shape
cmd-shape-insert-desc = Add a shape to the page in a box you give.
cmd-shape-move-label = Move Shape
cmd-shape-move-desc = Move a shape on the page.
cmd-shape-resize-label = Resize Shape
cmd-shape-resize-desc = Give a shape a new size and place.
cmd-shape-rotate-label = Rotate Shape
cmd-shape-rotate-desc = Turn a shape.
cmd-shape-select-label = Select Shape
cmd-shape-select-desc = Select a shape on the page.
cmd-shape-set-style-label = Format Shape
cmd-shape-set-style-desc = Change the outline color, outline width, or fill of a shape; with no shape selected, of the next shapes drawn.
cmd-space-insert-label = Insert Space Here
cmd-space-insert-desc = Push content beyond a line away, or pull it back.
cmd-spell-add-label = Add to Dictionary
cmd-spell-add-desc = Add a word to your dictionary so it is never flagged.
cmd-spell-ignore-label = Ignore All
cmd-spell-ignore-desc = Stop flagging a word until NoteCraft closes.
cmd-spell-replace-label = Replace Misspelling
cmd-spell-replace-desc = Replace the misspelled word at a position with a suggestion.
cmd-style-apply-label = Styles
cmd-style-apply-desc = Apply a heading or paragraph style to the selection.
cmd-table-align-label = Align
cmd-table-align-desc = Align the text of the selected columns.
cmd-table-delete-label = Delete Table
cmd-table-delete-desc = Delete the table.
cmd-table-delete-columns-label = Delete Columns
cmd-table-delete-columns-desc = Delete the columns of the selected cells.
cmd-table-delete-rows-label = Delete Rows
cmd-table-delete-rows-desc = Delete the rows of the selected cells.
cmd-table-header-row-label = Header Row
cmd-table-header-row-desc = Turn the header row of the table on or off.
cmd-table-insert-above-label = Insert Above
cmd-table-insert-above-desc = Insert a row above the selected cells.
cmd-table-insert-below-label = Insert Below
cmd-table-insert-below-desc = Insert a row below the selected cells.
cmd-table-insert-left-label = Insert Left
cmd-table-insert-left-desc = Insert a column to the left of the selected cells.
cmd-table-insert-right-label = Insert Right
cmd-table-insert-right-desc = Insert a column to the right of the selected cells.
cmd-table-select-label = Select Table
cmd-table-select-desc = Select the whole table.
cmd-table-select-cell-label = Select Cell
cmd-table-select-cell-desc = Select the text of the cell the caret is in.
cmd-table-select-column-label = Select Column
cmd-table-select-column-desc = Select the column the caret is in.
cmd-table-select-row-label = Select Row
cmd-table-select-row-desc = Select the row the caret is in.
cmd-tag-apply-label = Tags
cmd-tag-apply-desc = Apply a note tag to the selected paragraph.
cmd-tag-apply-nth-label = Apply Numbered Tag
cmd-tag-apply-nth-desc = Apply the note tag at a position of the gallery list (Ctrl+1 to Ctrl+9).
cmd-tag-custom-add-label = Add Tag
cmd-tag-custom-add-desc = Add a custom note tag to the gallery.
cmd-tag-custom-delete-label = Delete Tag
cmd-tag-custom-delete-desc = Remove a custom note tag from the gallery.
cmd-tag-custom-edit-label = Modify Tag
cmd-tag-custom-edit-desc = Rename a custom note tag or change its icon or colors.
cmd-tag-customize-label = Customize Tags
cmd-tag-customize-desc = Add, change, or reorder the note tags in the gallery.
cmd-tag-edit-label = Modify Tag
cmd-tag-edit-desc = Change the name, icon, or colors of any note tag, a default one included.
cmd-tag-find-label = Find Tags
cmd-tag-find-desc = List every tagged note in the Tags Summary pane.
cmd-tag-hide-label = Delete Tag from List
cmd-tag-hide-desc = Take a default note tag out of the gallery. Text already tagged keeps its icon.
cmd-tag-move-label = Move Tag
cmd-tag-move-desc = Move a note tag up or down the gallery list, which sets Ctrl+1 to Ctrl+9.
cmd-tag-remove-label = Remove Tag
cmd-tag-remove-desc = Remove all note tags from the selected paragraph.
cmd-tag-reset-label = Reset Tag
cmd-tag-reset-desc = Give a default note tag its built-in name, icon, and colors back.
cmd-tag-reset-all-label = Reset Tags
cmd-tag-reset-all-desc = Put the built-in tag list back: hidden tags return, defaults look as built.
cmd-tag-summary-close-label = Close Tags Summary
cmd-tag-summary-close-desc = Hide the Tags Summary pane.
cmd-tag-summary-create-page-label = Create Summary Page
cmd-tag-summary-create-page-desc = Write a Tags Summary page in the current section.
cmd-tag-summary-open-item-label = Go to Tagged Item
cmd-tag-summary-open-item-desc = Show the page of a tagged item with the caret at its paragraph.
cmd-tag-summary-refresh-label = Refresh Results
cmd-tag-summary-refresh-desc = Read the tags again and refresh the Tags Summary.
cmd-tag-summary-set-group-label = Group Tags By
cmd-tag-summary-set-group-desc = Choose how the Tags Summary groups its items.
cmd-tag-summary-set-scope-label = Tags Summary Scope
cmd-tag-summary-set-scope-desc = Choose where the Tags Summary looks.
cmd-tag-summary-set-unchecked-label = Show Only Unchecked Items
cmd-tag-summary-set-unchecked-desc = Hide checked To Do items in the Tags Summary.
cmd-tag-todo-label = To Do Tag
cmd-tag-todo-desc = Add or check a To Do checkbox on the selected paragraph.
cmd-text-clear-caret-label = Clear Caret
cmd-text-clear-caret-desc = Drop the text caret and selection, removing the container left if it is empty.
cmd-text-delete-label = Delete Text
cmd-text-delete-desc = Delete backward or forward by a character or a word.
cmd-text-enter-label = Enter
cmd-text-enter-desc = Start a new paragraph or list item, or a line break.
cmd-text-insert-label = Type Text
cmd-text-insert-desc = Type text at the caret, replacing the selection.
cmd-text-move-label = Move Caret
cmd-text-move-desc = Move the text caret by a character, word, or line, or extend the selection.
cmd-text-set-caret-label = Place Caret
cmd-text-set-caret-desc = Put the text caret at a position in the page text, or extend the selection to it.
cmd-text-tab-label = Tab
cmd-text-tab-desc = Move list items in or out a level.
cmd-view-alignment-guides-label = Alignment Guides
cmd-view-alignment-guides-desc = Snap dragged objects to nearby objects and show alignment guides.
cmd-view-dock-label = Dock to Desktop
cmd-view-dock-desc = Dock the window to the side of the screen.
cmd-view-full-page-label = Full Page View
cmd-view-full-page-desc = Show only the page.
cmd-view-hide-title-label = Hide Page Title
cmd-view-hide-title-desc = Hide the title, date, and time of the page.
cmd-view-mode-set-label = Color Mode
cmd-view-mode-set-desc = Use light, dark, or the system color mode.
cmd-view-mode-toggle-label = Dark Mode
cmd-view-mode-toggle-desc = Switch between light and dark mode.
cmd-view-navigation-toggle-label = Navigation Panes
cmd-view-navigation-toggle-desc = Show or hide the notebook, section, and page lists.
cmd-view-new-docked-window-label = New Docked Window
cmd-view-new-docked-window-desc = Open another window docked to the side of the screen.
cmd-view-new-window-label = New Window
cmd-view-new-window-desc = Open another window on the same notebooks, showing the page you pick there.
cmd-view-normal-label = Normal View
cmd-view-normal-desc = Show the ribbon and the navigation panes.
cmd-view-page-color-label = Page Color
cmd-view-page-color-desc = Set the background color of the page.
cmd-view-paper-size-label = Paper Size
cmd-view-paper-size-desc = Set the paper size of the page.
cmd-view-ribbon-layout-label = Ribbon Layout
cmd-view-ribbon-layout-desc = Use the classic or the simplified ribbon.
cmd-view-ribbon-show-label = Show Ribbon
cmd-view-ribbon-show-desc = Always show the ribbon, show only its tabs, or hide it until the pointer reaches the top.
cmd-view-ribbon-toggle-label = Collapse the Ribbon
cmd-view-ribbon-toggle-desc = Show only the ribbon tab names.
cmd-view-rule-line-color-label = Rule Line Color
cmd-view-rule-line-color-desc = Set the color of the rule lines and grid on the page.
cmd-view-rule-lines-label = Rule Lines
cmd-view-rule-lines-desc = Show rule lines or a grid on the page.
cmd-view-snap-to-grid-label = Snap to Grid
cmd-view-snap-to-grid-desc = Snap dragged objects to the rule lines or grid of the page.
cmd-view-theme-set-label = Theme
cmd-view-theme-set-desc = Switch to another theme preset.
cmd-view-zoom-label = Zoom
cmd-view-zoom-desc = Set the zoom level.
cmd-view-zoom-actual-label = 100%
cmd-view-zoom-actual-desc = Zoom to 100 percent.
cmd-view-zoom-in-label = Zoom In
cmd-view-zoom-in-desc = Zoom in on the page.
cmd-view-zoom-out-label = Zoom Out
cmd-view-zoom-out-desc = Zoom out of the page.
cmd-view-zoom-page-width-label = Page Width
cmd-view-zoom-page-width-desc = Zoom so the page fills the window width.
cmd-window-close-label = Close Window
cmd-window-close-desc = Close one of the extra windows.

## Ribbon: shared pieces
ribbon-coming-soon = Coming Soon
ribbon-gallery-up = { $name } up
ribbon-gallery-down = { $name } down
ribbon-gallery-tag-shortcut = { $name } (Ctrl+{ $number })
ribbon-colors-theme = Theme Colors
ribbon-colors-standard = Standard Colors
ribbon-colors-recent = Recent Colors
ribbon-qat-customize = Customize Quick Access Toolbar

## Ribbon: menus and pickers
ribbon-papers-rule-lines = Rule Lines
ribbon-papers-grid-lines = Grid Lines
ribbon-papers-ruled-lines = Ruled Lines
ribbon-background-rule-line-color = Rule Line Color
ribbon-background-always-rule-lines = Always Create Pages with Rule Lines
ribbon-background-page-color = Page Color
ribbon-colors-field = Color
ribbon-colors-field-hint = #RRGGBBAA or rgba(r, g, b, a)
ribbon-colors-field-invalid = Not a color: use #RRGGBB, #RRGGBBAA, rgb(), or rgba()
ribbon-colors-more = More Colors...
ribbon-colors-dialog-title = Colors
ribbon-colors-tab-standard = Standard
ribbon-colors-tab-custom = Custom
ribbon-colors-new = New { $color }
ribbon-colors-current = Current
ribbon-table-size = Table size
ribbon-table-choose-size = Choose a size
ribbon-table-size-caption = { $columns } x { $rows } Table
ribbon-table-insert = Insert Table
ribbon-pin = Pin the Ribbon
ribbon-display-options = Ribbon Display Options
ribbon-pin-tooltip = { $label } (Ctrl+F1)
ribbon-layout-heading = Ribbon Layout
ribbon-layout-classic = Classic Ribbon
ribbon-layout-simplified = Simplified Ribbon
ribbon-show-heading = Show Ribbon
ribbon-show-full-screen = Full-screen mode
ribbon-show-tabs-only = Show tabs only
ribbon-show-always = Always show Ribbon
ribbon-qat-remove = Remove from Quick Access Toolbar
ribbon-qat-add = Add to Quick Access Toolbar
ribbon-qat-reset = Reset to Default
ribbon-qat-show-below = Show Quick Access Toolbar Below the Ribbon
ribbon-qat-show-above = Show Quick Access Toolbar Above the Ribbon
ribbon-qat-order = Order
ribbon-qat-move-up = Move Up
ribbon-qat-move-down = Move Down
ribbon-qat-move-up-item = Move Up: { $name }
ribbon-qat-move-down-item = Move Down: { $name }
ribbon-qat-remove-item = Remove: { $name }
ribbon-qat-pen-color = Pen Color
ribbon-gallery-more = More { $name }
ribbon-picker-hue = Hue
ribbon-picker-transparency = Transparency
ribbon-picker-saturation = Saturation and brightness
ribbon-shapes-heading = Shapes
ribbon-shapes-fill = Shape Fill
ribbon-shapes-outline = Shape Outline
ribbon-shapes-weight = Shape Weight
ribbon-more-options = More Options
ribbon-combo-list = { $label } list

## Shared dialog buttons
dialog-ok = OK
dialog-cancel = Cancel

## Ribbon: pen tools
ink-color-olive-brown = Olive Brown
ink-color-burnt-orange = Burnt Orange
ink-color-hot-pink = Hot Pink
ink-color-red = Red
ink-color-lavender = Lavender
ink-color-violet = Violet
ink-color-pink = Pink
ink-color-light-blue = Light Blue
ink-color-teal-blue = Teal Blue
ink-color-dark-teal = Dark Teal
ink-color-green = Green
ink-color-dark-green = Dark Green
ink-color-white = White
ink-color-light-gray = Light Gray
ink-color-gray = Gray
ink-color-black = Black
ink-color-orange = Orange
ink-color-yellow = Yellow
ink-color-turquoise = Turquoise
ink-color-blue = Blue
ink-color-purple = Purple
ink-texture-plain = Pen
ink-texture-pencil = Pencil
ink-texture-rainbow = Rainbow
ink-texture-galaxy = Galaxy
ink-texture-lava = Lava
ink-texture-ocean = Ocean
ink-texture-gold = Gold
ink-texture-silver = Silver
ink-texture-bronze = Bronze
ink-texture-rose-gold = Rose Gold
ribbon-tool-highlighter = { $color } Highlighter
ribbon-tool-pen = { $color } Pen
ribbon-tool-pencil = { $color } Pencil
ribbon-tool-textured = { $texture } Pen
ribbon-tool-click-again = { $label }
    Click again for thickness and color
ribbon-tool-thickness = Thickness
ribbon-tool-colors = Colors
ribbon-tool-eyedropper = Eyedropper
ribbon-tool-eyedropper-tip = Click ink on the page to take its color
ribbon-tool-delete = Delete Tool
ribbon-tool-stroke-preview = Stroke preview
ribbon-tool-thinner = Thinner
ribbon-tool-thicker = Thicker
ribbon-tool-size-pt = { $width } pt

## File backstage
backstage-back = Back
backstage-back-tip = Back to your notes (Esc)
backstage-new-notebook-hint = Choose a folder for the new notebook.
backstage-choose-folder = Choose a Folder
backstage-page-format = Page format
backstage-convert-markdown = Convert to Markdown
backstage-storage-title = Storage format
backstage-storage-markdown = This notebook is a folder of Markdown pages.
backstage-storage-onenote = This notebook is stored in OneNote format. Its pages are saved in its OneNote section files (.one).
backstage-storage-to-onenote = Convert to OneNote Format
backstage-storage-to-markdown = Convert to Markdown Folder
backstage-save-as-intro = Save the notebook in another format. Markdown opens the new folder in place of this notebook and keeps the original; the other formats save a copy and leave the notebook as it is.
backstage-save-as-markdown = Markdown Notebook Folder
backstage-save-as-markdown-hint = Writes a new folder of Markdown pages, then opens it in place of this notebook. The original notebook is kept.
backstage-save-as-onenote-section = OneNote Section (.one)
backstage-save-as-onenote-section-hint = The section shown now as one OneNote section file.
backstage-save-as-onenote-package = OneNote Package (.onepkg)
backstage-save-as-onenote-package-hint = The whole notebook as one package that OneNote opens.
backstage-save-as-onenote-folder = OneNote Notebook Folder
backstage-save-as-onenote-folder-hint = A new folder with a table of contents and one file per section.
session-convert-warning = Converting this page to markdown removes its ink and the positions of its notes, pictures, and files. The text is kept. This cannot be undone.
export-pdf-intro = Save as a PDF file. Text stays selectable and links keep working.
export-pdf-page = Export Page
export-pdf-page-hint = The page shown now, cut into paper-sized pages if it is long.
export-pdf-section = Export Section
export-pdf-section-hint = Every page of the section shown now, one after another. Links between those pages jump inside the PDF.
export-html-intro = Save as one HTML file that opens in any browser. Pictures, ink, shapes, and equations are inside it, and links between pages of a section export jump inside the file.
export-html-page = Export Page as HTML
export-html-page-hint = The page shown now.
export-html-section = Export Section as HTML
export-html-section-hint = Every page of the section shown now, with a list of the pages at the top. The file is limited to 64 MB; pictures past that are left out and the page says so.
export-zip-intro = Save the whole notebook folder as a zip file, as it is on disk. The search index is left out; it is rebuilt when the notebook is opened.
export-zip-button = Export Notebook as Zip
export-markdown-intro = Save as Markdown, plain text that any editor opens. A report lists what Markdown has no form for. The notebook you are working in is not changed.
export-markdown-page = Export Page to Markdown
export-markdown-page-hint = The page shown now as one .md file (a .notecraft file when it has ink or shapes). A page with attachments becomes a folder with the page and an attachments folder.
export-markdown-section = Export Section to Markdown
export-markdown-section-hint = The section shown now as a new folder of Markdown pages.
export-markdown-notebook = Export Notebook to Markdown
export-markdown-notebook-hint = The whole notebook as a new Markdown notebook folder, with its section groups as folders, that NoteCraft opens.
export-onenote-intro = Save as OneNote files that OneNote opens. A report lists what OneNote cannot hold.
export-onenote-section = Export Section as OneNote Section
export-onenote-section-hint = The section shown now as one OneNote section file (.one).
export-onenote-package = Export Notebook as OneNote Package
export-onenote-package-hint = The whole notebook as one package (.onepkg).
export-onenote-folder = Export Notebook as OneNote Folder
export-onenote-folder-hint = A new folder with a table of contents (.onetoc2) and one .one file per section.

## Navigation panes, history, search, templates, tags summary, customize tags
nav-new-section = New Section
nav-new-section-group = New Section Group
nav-close-notebook = Close Notebook
nav-new-page = New Page
nav-move-to-top-level = Move to Top Level
nav-copy-link-to-page = Copy Link to Page
nav-delete-page = Delete Page
nav-move-up = Move Up
nav-move-down = Move Down
nav-make-subpage = Make Subpage
nav-promote-subpage = Promote Subpage
nav-add-a-page-to-this-section = Add a page to this section (Ctrl+N)
nav-no-section-is-open = No section is open.
nav-this-section-is-empty = This section is empty.
nav-new-section-ctrl-t = New Section (Ctrl+T)
nav-notebooks = Notebooks
history-delete-all = Delete All
history-keep-items = Keep Items
history-restore-version = Restore Version
history-delete-version = Delete Version
history-close-this-pane = Close this pane
history-make-this-version-the-page-the = Make this version the page. The text now on the page is kept as a version.
history-delete-this-version-for-good = Delete this version for good
history-delete-everything-here-for-good = Delete everything here for good
history-put-it-back-where-it-was = Put it back where it was
history-delete-it-for-good = Delete it for good
history-select-a-page-to-see-its = Select a page to see its earlier versions.
history-no-earlier-versions-yet-notecraft-keeps = No earlier versions yet. NoteCraft keeps a copy of a page before it saves over it, at most once every 10 minutes.
history-select-a-version-to-read-it = Select a version to read it here.
history-read-only-view = Read-only view of this version. Nothing here can be edited.
history-version-view = Page as it was in this version
history-this-version-has-no-text = This version has no text.
history-deleted-pages-and-sections-are-kept = Deleted pages and sections are kept here for 60 days.
history-the-recycle-bin-is-empty = The Recycle Bin is empty.
history-empty-recycle-bin = Empty Recycle Bin
search-close-the-search-results-esc = Close the search results (Esc)
search-sort-by = Sort by
search-type-to-search-page-titles-and = Type to search page titles and text.
templates-close-the-templates-pane = Close the Templates pane
templates-add-a-page-from-this-template = Add a page from this template
templates-delete-this-template-for-good = Delete this template for good
templates-template-name = Template name
templates-templates = Templates
templates-click-a-template-to-add-a = Click a template to add a page made from it.
templates-save-current-page-as-a-template = Save current page as a template
templates-your-own-templates-need-a-settings = Your own templates need a settings folder.
templates-the-whole-page-is-kept = The whole page is kept: text, ink, shapes, pictures, and positions.
templates-default-template-for-new-pages-in = Default template for new pages in this section
templates-default-template-for-new-pages = Default template for new pages
tags-summary-refresh-results = Refresh Results
tags-summary-close-the-tags-summary = Close the Tags Summary
tags-summary-write-a-new-page-in-this = Write a new page in this section listing these items
tags-summary-tags-summary = Tags Summary
tags-summary-group-tags-by = Group tags by
tags-summary-press-refresh-results-to-list-tagged = Press Refresh Results to list tagged notes.
tags-summary-create-summary-page = Create Summary Page
tags-summary-show-only-unchecked-items = Show only unchecked items
customize-tags-yes-reset = Yes, reset
customize-tags-reset = Reset
customize-tags-put-the-built-in-tag-list = Put the built-in tag list back
customize-tags-tags = Tags
customize-tags-the-first-nine-tags-are-ctrl = The first nine tags are Ctrl+1 to Ctrl+9.
customize-tags-put-the-built-in-tags-back = Put the built-in tags back? Deleted tags return and default tags look as built. Your own tags stay.
customize-tags-pick-a-tag-to-change-it = Pick a tag to change it, or add a new one.
customize-tags-display-name = Display name
customize-tags-icon = Icon
customize-tags-reset-tags = Reset Tags
customize-tags-new-tag = New Tag

## Panes: hand-written messages
nav-color-orange = Orange
nav-color-blue = Blue
nav-color-purple = Purple
nav-color-green = Green
nav-color-pink = Pink
nav-color-yellow = Yellow
nav-color-teal = Teal
nav-color-gray = Gray
nav-notebook-color = Notebook Color
nav-notebook-properties = Properties
nav-section-color = Section Color
nav-delete-section-group = Delete Section Group
nav-delete-section = Delete Section
nav-expand-subpages = Expand Subpages
nav-collapse-subpages = Collapse Subpages
nav-add-page = Add Page
nav-section-link = + New Section
nav-section-link-tip = Add a section to this notebook (Ctrl+T)
nav-more-sections = More Sections
history-page-versions = Page Versions
history-versions-count = { $count ->
    [one] { $count } earlier version of this page
   *[other] { $count } earlier versions of this page
}
history-version-name = Version { $when }
history-version-name-by = Version { $when } by { $author }
history-version-by = By { $author }
history-notebook-recycle-bin = Notebook Recycle Bin
history-confirm-empty = { $count ->
    [one] Delete { $count } item for good? This cannot be undone.
   *[other] Delete { $count } items for good? This cannot be undone.
}
history-original-place-top = Original place: top of the notebook
history-original-place = Original place: { $place }
history-deleted-when = Deleted { $when }
history-restore-item = Restore { $title }
history-delete-item = Delete { $title }
history-item-title-kind = { $title } ({ $kind })
trash-kind-page = Page
trash-kind-section = Section
trash-kind-section-group = Section group
search-scope-label = Search scope
search-sort-label = Sort results by
search-scope-this-page = This Page
search-scope-this-section = This Section
search-scope-this-section-group = This Section Group
search-scope-this-notebook = This Notebook
search-scope-all-notebooks = All Notebooks
search-sort-relevance = Relevance
search-sort-section = Section
search-sort-title = Title
search-sort-date-modified = Date Modified
search-results-first = { $count ->
    [one] First { $count } result
   *[other] First { $count } results
}
search-results-count = { $count ->
    [0] No results.
    [one] { $count } result
   *[other] { $count } results
}
tags-summary-group-label = Group tags by
tags-summary-scope-label = Tags search scope
tags-summary-group-tag-name = Tag name
tags-summary-group-section = Section
tags-summary-group-page-title = Page title
tags-summary-group-date = Date
tags-summary-notes-first = { $count ->
    [one] First { $count } note
   *[other] First { $count } notes
}
tags-summary-notes-count = { $count ->
    [0] No tagged notes found.
    [one] { $count } note
   *[other] { $count } notes
}

## Built-in templates: names and categories (shown in the Page Templates pane)
template-blank-name = Blank
template-blank-lined-name = Lined Page
template-blank-grid-name = Grid Page
template-blank-cream-name = Cream Lined Page
template-blank-blue-name = Blue Grid Page
template-lecture-name = Simple Lecture Notes
template-lecture-detailed-name = Detailed Lecture Notes
template-meeting-name = Simple Meeting Notes
template-meeting-detailed-name = Detailed Meeting Notes
template-project-name = Project Overview
template-decor-journal-name = Garden Journal
template-decor-night-name = Night Sky
template-decor-header-name = Accent Header
template-todo-name = To Do List
template-todo-prioritized-name = Prioritized To Do List
template-weekly-name = Weekly Planner
template-category-blank = Blank
template-category-academic = Academic
template-category-business = Business
template-category-decorative = Decorative
template-category-planners = Planners
template-category-my-templates = My Templates

templates-default-suffix = { $name } (default)
templates-use-name = Use template { $name }
templates-preview-of = Preview of { $name }
templates-delete-name = Delete template { $name }
customize-tags-title = Customize Tags
customize-tags-move-up = Move Up
customize-tags-move-down = Move Down
customize-tags-default-note = A default tag. It is stored as #{ $slug } on the page, whatever its name.
customize-tags-font-color = Font color
customize-tags-highlight-color = Highlight color
customize-tags-remove-tip = Take this tag out of the list. Text already tagged keeps its icon.
customize-tags-delete-tip = Delete this tag. Text already tagged keeps its name.

## Shared dialog and pane words
dialog-close = Close
dialog-rename = Rename
dialog-save = Save
dialog-delete = Delete
dialog-restore = Restore
dialog-none = None
dialog-search = Search

## Dialogs, bars, status bar, toasts, canvas, and the app shell
about-about-notecraft = About NoteCraft
about-copy = Copy
about-whats-new = What's New
whats-new-no-release-notes-are-available = No release notes are available.
start-open-a-notebook-to-get-started = Open a notebook to get started.
start-recent = Recent
start-notebooks-and-pages-you-open-show = Notebooks and pages you open show up here.
find-search-this-page = Search this page
find-find = Find
find-next = Next
find-previous = Previous
missing-item-remove-from-recent = Remove from Recent
missing-item-keep = Keep
window-close-window = Close Window

## Canvas
canvas-move-container = Move container
canvas-resize-container = Resize container
canvas-no-pages-match = No pages match.
canvas-opens-the-linked-notecraft-page = Opens the linked NoteCraft page
canvas-more-than-one-page-matches-opens = More than one page matches. Opens the closest:
canvas-ignore-all = Ignore All
canvas-replay-from-here = Replay from Here
canvas-add-to-dictionary = Add to Dictionary

## About page
about-description = A clean-room, open-source note-taking app compatible with the OneNote workflow.
about-license-line = Dual-licensed under the MIT License or the Apache License, Version 2.0, at your option.
about-trademark-notice = Microsoft, OneNote, Office, and Microsoft 365 are trademarks of the Microsoft group of companies. NoteCraft is an independent open-source project. It is not affiliated with, sponsored by, or endorsed by Microsoft Corporation. These names are used only to describe the workflow NoteCraft is compatible with. NoteCraft contains no Microsoft code, artwork, icons, fonts, or templates.
about-third-party-sentence = NoteCraft is built with open-source Rust crates, each under its own license. They are listed in the source repository (Cargo.lock).
about-version = Version
about-commit = Commit
about-build-date = Build date
about-build-profile = Build profile
about-target = Target
about-system = System
about-app-id = App ID
about-copyright = Copyright
about-folders = Folders
about-settings-folder = Settings folder
about-no-settings-folder = none (settings are kept in memory)
about-log-folder = Log folder
about-no-log-folder = none (file logging is off)
about-license = License
about-mit-license = MIT License
about-apache-license = Apache License, Version 2.0
about-third-party-notices = Third-party notices
about-bundled-assets = Bundled assets and adapted code
about-links = Links
about-source-code = Source code
about-report-an-issue = Report an issue
about-releases = Releases
about-unknown = unknown
about-diagnostics-title = NoteCraft { $value }
about-diagnostics-commit = Commit: { $value }
about-diagnostics-built = Built: { $value }
about-diagnostics-profile = Profile: { $value }
about-diagnostics-target = Target: { $value }
about-diagnostics-os = OS: { $value }

## Question bars
bar-recovery = { $count ->
    [one] NoteCraft found unsaved changes to { $count } page from the last session.
   *[other] NoteCraft found unsaved changes to { $count } pages from the last session.
}
bar-conflict = This page was changed outside NoteCraft. Your version is still open.
bar-conflict-onenote = OneNote changed this section while it was open here. Your version is still open.
bar-not-utf8 = This page is not saved as UTF-8 text. NoteCraft read it as { $encoding } and opened it read-only.
bar-canvas-unreadable = The ink and layout of this page could not be read, so it is read-only.
bar-pasted-url = This is a link to a page in this notebook. Make it a page link?
bar-link-rename = { $count ->
    [one] This page was renamed outside NoteCraft. Update { $count } link to it?
   *[other] This page was renamed outside NoteCraft. Update { $count } links to it?
}
bar-repair = Repair
bar-update-links = Update links
bar-not-now = Not now
bar-make-page-link = Make page link
bar-keep-as-link = Keep as link
bar-convert-to-utf8 = Convert to UTF-8
bar-discard = Discard
bar-keep-my-version = Keep my version
bar-use-outside-version = Use outside version
bar-onenote-loss = { $count ->
    [one] Saving this page in OneNote format would lose one kind of content. Save anyway?
   *[other] Saving this page in OneNote format would lose { $count } kinds of content. Save anyway?
}
bar-onenote-save-anyway = Save anyway
bar-keep-editing = Keep editing

## Status bar, toasts, find, replay, start page, dialogs
status-zoom-in = Zoom In
status-zoom-out = Zoom Out
status-zoom-100 = 100%
status-zoom-page-width = Page Width
status-page-position = Page { $page } of { $total }
status-cannot-save = Cannot save: { $reason }
status-not-saved-conflict = Not saved: changed outside NoteCraft
status-not-saved-onenote-conflict = Not saved: OneNote changed this section
status-unsaved-changes = Unsaved changes
status-saved = Saved
status-onenote-format = OneNote format
status-onenote-not-written = OneNote format ({ $count } not written)
status-onenote-format-tip = This notebook is stored in OneNote format. Pages are saved in its .one files.
status-zoom = Zoom { $percent }%
toast-coming-soon = Coming Soon: { $label }
toast-unknown-command = Unknown command: { $id }
toast-invalid-args = { $label }: { $reason }
toast-internal-error = { $label } ran into a problem. Your notes were not changed.
find-label = Find on page
find-match-of = { $index } of { $count }
find-no-matches = No matches
replay-rewind = Rewind
replay-skip-back = Skip back
replay-play = Play
replay-pause = Pause
replay-skip-forward = Skip forward
replay-position = Replay position
replay-close = Close replay
replay-speed = Replay speed
start-new-notebook = New Notebook
start-open-notebook = Open Notebook
start-open-file = Open File
start-clear-recent = Clear Recent
start-kind-notebook = Notebook
start-kind-page = Page
start-recent-detail = { $kind }  { $path }
whats-new-title = What's New
whats-new-heading = NoteCraft { $version }
whats-new-version-current = Version { $version } (this version)
whats-new-version = Version { $version }
missing-item-title = Not Found
missing-item-notebook = The notebook folder "{ $name }" was not found. It may have been moved, renamed, or deleted.
missing-item-page = The page file "{ $name }" was not found. It may have been moved, renamed, or deleted.
insert-table-title = Insert Table
window-title-page-notebook = { $page } - { $notebook } - NoteCraft
window-title-page = { $page } - NoteCraft
window-title = NoteCraft
picker-filter-pictures = Pictures
picker-filter-pages = NoteCraft pages
picker-filter-markdown = Markdown
picker-filter-page = NoteCraft page
picker-filter-onenote = OneNote files
picker-filter-all-openable = NoteCraft pages and OneNote files
a11y-scroll-horizontal = Horizontal
a11y-scroll-vertical = Vertical

## Print dialog and app shell
print-print-to = Print to
print-pages = Pages
print-paper = Paper
print-include = Include
print-preview = Preview
print-nothing-to-preview = Nothing to preview.
print-previous = Previous
print-next = Next
print-size = Size
print-scale = Scale
print-page-title-and-date = Page title and date
print-rule-lines = Rule lines
print-page-color = Page color
print-page-range = Page range
print-scale-percent = Scale percent
print-printer = Printer
print-pdf-file = PDF file
print-current-page = Current page
print-current-section = Current section
print-portrait = Portrait
print-landscape = Landscape
app-exit-full-page-view-f11-or = Exit Full Page View (F11 or Esc)
app-normal-view = Normal View

## App shell: toasts, region names, dialog titles
region-zoom = Zoom 100%
region-notebooks = Notebooks
region-add-page = Add Page
region-canvas = Canvas
splitter-notebooks = Notebook pane width
splitter-pages = Page list width
toast-save-failed = Cannot save this page: { $reason }. Your changes are kept, and NoteCraft will try again.
toast-quit-kept = { $count ->
    [one] { $count } page could not be saved. It is kept for recovery the next time NoteCraft starts.
   *[other] { $count } pages could not be saved. They are kept for recovery the next time NoteCraft starts.
}
toast-export-pdf-done = { $pages ->
    [one] Saved { $pages } page as a PDF: { $path }
   *[other] Saved { $pages } pages as a PDF: { $path }
}{ $files_left_out ->
    [0] { "" }
   *[other] . { $files_left_out } attached file(s) are shown as an icon and name only (missing or too large to embed).
}
toast-export-html-done = { $pages ->
    [one] Saved { $pages } page as an HTML file: { $path }
   *[other] Saved { $pages } pages as an HTML file: { $path }
}{ $truncated ->
    [yes] . The file reached its { $limit_mb } MB limit, so the last pages are not in it.
   *[no] { "" }
}{ $left_out ->
    [0] { "" }
   *[other] . { $left_out } picture(s) were left out to stay under { $limit_mb } MB.
}{ $files_left_out ->
    [0] { "" }
   *[other] . { $files_left_out } attached file(s) are shown as an icon and name only (missing or too large to embed).
}
toast-export-zip-done = { $files ->
    [one] Saved the notebook ({ $files } file) as a zip: { $path }
   *[other] Saved the notebook ({ $files } files) as a zip: { $path }
}{ $skipped ->
    [0] { "" }
    [one] . { $skipped } item could not be added.
   *[other] . { $skipped } items could not be added.
}
toast-export-markdown-done = { $pages ->
    [one] Saved { $pages } page as Markdown: { $path }
   *[other] Saved { $pages } pages as Markdown: { $path }
}{ $findings ->
    [0] { "" }
    [one] . Markdown has no form for { $findings } item; the report is open.
   *[other] . Markdown has no form for { $findings } items; the report is open.
}
toast-save-as-markdown-done = Saved the notebook as Markdown and opened it: { $path }{ $findings ->
    [0] { "" }
    [one] . Markdown has no form for { $findings } item; the report is open.
   *[other] . Markdown has no form for { $findings } items; the report is open.
}
toast-export-onenote-done = { $pages ->
    [one] Saved { $pages } page
   *[other] Saved { $pages } pages
}{ $sections ->
    [one] { " " }in { $sections } section as OneNote files: { $path }
   *[other] { " " }in { $sections } sections as OneNote files: { $path }
}{ $findings ->
    [0] { "" }
    [one] . OneNote cannot hold { $findings } item; the report is open.
   *[other] . OneNote cannot hold { $findings } items; the report is open.
}
toast-onenote-sync = { $not_written ->
    [0] { $saved ->
        [one] Saved { $saved } page to OneNote format.
       *[other] Saved { $saved } pages to OneNote format.
    }
    [one] { $not_written } page was not written: { $reason }
   *[other] { $not_written } pages were not written. The first: { $reason }
}
toast-onenote-converted = Converted the notebook to { $format } format.
toast-open-path-invalid = Cannot open { $path }: the path is not valid text.
toast-open-path-missing = Cannot open { $path }: it does not exist.
toast-file-not-opened = The file could not be opened.
toast-copied-link = Copied a link to the page.
toast-copied-about = Copied the version and build details.
toast-printed-to-pdf = { $sheets ->
    [one] Printed { $sheets } sheet to a PDF file: { $path }
   *[other] Printed { $sheets } sheets to a PDF file: { $path }
}
toast-import-onenote-done = Converted { $pages } pages from OneNote into { $path }.{ $findings ->
    [0] { "" }
   *[other] { " " }Some content was not imported. Open the Import report page at the top of the notebook for the list.
}
toast-open-warnings = { $count ->
    [one] Opened with a warning: { $first }
   *[other] Opened with { $count } warnings. First: { $first }
}
toast-no-clipboard-picture = There is no picture on the clipboard.
toast-print-sent = Sent to the printer. { $receipt }
toast-print-failed = The print job was not sent: { $why }
picker-title-new-notebook = Choose a Folder for the New Notebook
picker-title-open-notebook = Open Notebook
picker-title-open-file = Open File
picker-title-import-onenote = Choose a Folder for the Converted Notebook
picker-title-export-pdf = Export to PDF
picker-title-export-html = Export to HTML
picker-title-export-zip = Export Notebook as Zip
picker-title-export-onenote-section = Export Section as OneNote Section
picker-title-export-onenote-package = Export Notebook as OneNote Package
picker-title-export-markdown-page = Export Page to Markdown
picker-title-export-markdown-section = Choose a New Folder for the Section
picker-title-export-markdown-notebook = Choose a New Folder for the Markdown Notebook
picker-title-save-as-markdown = Choose a New Folder for the Markdown Notebook
picker-title-save-copy-folder = Choose a New Folder for the Copy
picker-title-file-printout = Insert File Printout
picker-title-insert-picture = Insert Picture
picker-title-attach-file = Attach File
attach-not-a-file = the file does not exist or is not a file
attach-too-large = the file is too large
attach-no-free-name = no free name in the attachments folder
attach-io = the file could not be copied: { $error }
attach-not-found = that file could not be found.
picker-title-print-pdf = Print to PDF File

## Print dialog
print-title = Print
print-unavailable = Printing is not available in this window.
print-choose-a-printer = Choose a printer
print-refresh = Refresh
print-copies = Copies
print-printer-default = Printer default
print-two-sided = Two-sided
print-one-sided = One-sided
print-flip-long-edge = Flip on long edge
print-flip-short-edge = Flip on short edge
print-black-and-white = Black and white
print-save-as-pdf = Save as PDF...
print-button = Print
print-finding-printers = Looking for printers...
print-no-printers = No printers were found. You can still save a PDF file.
print-discovery-failed = The printer list could not be read.
print-sending-to = Sending to { $printer }...
print-sent = Sent: { $receipt }
print-failed = The job was not sent: { $why }
print-worker-stopped = The print job stopped unexpectedly.
print-preview-of-sheet = Preview of sheet { $number } of { $total }
print-sheet-of = Sheet { $number } of { $total }
print-pages-to-print = { $pages ->
    [one] { $pages } page to print
   *[other] { $pages } pages to print
}
print-preview-first-pages = The preview shows the first { $count } pages. All of them print.
print-preview-first-sheets = The preview shows the first { $count } sheets.
print-paper-same-as-page = Same as the page
print-scale-fit = Fit to page width
print-scale-actual = Actual size (100%)
print-scale-custom = Custom

## Canvas and small dialogs
canvas-formula-error = Cannot show this formula: { $why }
canvas-page-list = Page list
canvas-page-title = Title of this page
canvas-link-missing = No page named "{ $target }". Click to create it.
canvas-picture-name = Picture { $alt }
canvas-attachment-open = Open { $name }
canvas-pictures-too-many = too many pictures on this page
canvas-picture-not-found = not a picture file in this notebook
canvas-picture-missing = the file is missing
canvas-picture-too-large = the picture is too large
canvas-picture-unsupported = not a PNG, JPEG, WebP, or SVG picture
canvas-picture-damaged = the picture is damaged
canvas-no-spelling-suggestions = (No spelling suggestions)
history-size-bytes = { $bytes } bytes
history-size-kb = { $size } KB
history-size-mb = { $size } MB
insert-table-range = 1 to { $max }
insert-table-columns = Number of columns:
insert-table-rows = Number of rows:

## Engine: errors shown to the user when an edit or insert fails
edit-that-notebook-is-not-open = that notebook is not open
edit-a-single-page-opened-on-its = a single page opened on its own has no sections; open its notebook folder to organize pages
edit-this-is-a-sample-notebook-open = this is a sample notebook; open or create a notebook folder first
edit-nothing-with-that-id-is-open = nothing with that id is open
edit-the-change-could-not-be-made = the change could not be made; nothing was changed
edit-no-page-with-that-id = no page with that id
edit-no-section-with-that-id = no section with that id
edit-the-page-could-not-be-moved = the page could not be moved there
edit-a-page-cannot-move-to-another = a page cannot move to another notebook
edit-the-page-has-no-subpages = the page has no subpages
edit-a-section-cannot-hold-sections = a section cannot hold sections
edit-no-section-group-with-that-id = no section group with that id
edit-section-groups-can-be-nested-8 = section groups can be nested 8 levels deep at most
edit-a-section-group-cannot-move-into = a section group cannot move into itself
edit-a-notebook-name-is-1-to = a notebook name is 1 to 256 characters with no control characters
edit-the-notebook-could-not-be-closed = the notebook could not be closed
edit-that-path-is-not-a-folder = that path is not a folder
edit-that-template-is-not-available = that template is not available
edit-templates-cannot-be-saved-there-is = templates cannot be saved: there is no settings folder
edit-no-page-is-shown = no page is shown
edit-give-the-template-a-name = give the template a name
edit-this-page-cannot-be-saved-as = this page cannot be saved as a template now
edit-this-page-is-too-large-to = this page is too large to be a template
edit-this-page-has-too-many-pictures = this page has too many or too large pictures to keep in a template
edit-only-your-own-templates-can-be = only your own templates can be deleted
edit-a-default-template-is-set-on = a default template is set on a section, not a section group
edit-the-default-template-could-not-be = the default template could not be set; nothing was changed
edit-no-notebook-is-shown = no notebook is shown
edit-a-page-opened-on-its-own = a page opened on its own has no Recycle Bin
edit-this-is-a-sample-notebook-it = this is a sample notebook; it has no Recycle Bin
edit-that-item-is-not-in-the = that item is not in the Recycle Bin any more
edit-the-item-could-not-be-restored = the item could not be restored; nothing was changed
edit-create-a-section-first-then-restore = create a section first, then restore the page there
insert-open-a-page-first = open a page first.
insert-this-page-is-read-only = this page is read-only.
insert-this-page-cannot-be-changed-yet = this page cannot be changed yet.
insert-this-page-has-too-many-pictures = this page has too many pictures or files placed.
insert-the-page-could-not-be-changed = the page could not be changed.
insert-open-a-notebook-folder-first = open a notebook folder first.
insert-this-page-cannot-take-pictures-or = this page cannot take pictures or files yet.
insert-pictures-must-be-png-jpeg-webp = pictures must be PNG, JPEG, WebP, or SVG files.
insert-this-page-cannot-take-files-yet = this page cannot take files yet.
insert-that-file-could-not-be-found = that file could not be found.
insert-the-pdf-is-too-large-over = the PDF is too large (over 64 MB).
insert-that-file-could-not-be-read = that file could not be read.
insert-that-file-is-not-a-pdf = that file is not a PDF.
insert-that-picture-is-not-on-the = that picture is not on the page.

## Engine and storage: notices, toasts, and print range errors
notice-not-utf8 = This page is not saved as UTF-8 text, so NoteCraft opened it read-only.
notice-cut-short = The page is very large and was cut short.
notice-cut-short-not-utf8 = The page is very large and was cut short. This page is not saved as UTF-8 text, so NoteCraft opened it read-only.
notice-convert-failed = { $notice } It could not be converted: { $reason }.
notice-canvas-unparseable = The ink and layout data in this page could not be read. The page is shown as text and left as it is on disk.
notice-canvas-too-large = The ink and layout data in this page is too large to open. The page is shown as text and left as it is on disk.
notice-canvas-newer-format = This page was saved by a newer version of NoteCraft (format { $format }). It is shown read-only.
notice-canvas-too-many-strokes = This page has { $count } ink strokes; only the first { $max } are drawn. The rest are kept in the file, and the page is read-only.
notice-file-gone = This page's file was moved or deleted outside NoteCraft.
notice-onenote-section-gone = This page's section file was moved or deleted outside NoteCraft.
notice-onenote-page-gone = This page is no longer in its section file. It was deleted or moved in OneNote.
notice-convert-markdown-failed = Could not convert this page to markdown: { $error }
toast-links-update = { $failed ->
    [yes] Links were not updated because a page changed.
   *[no] { $links ->
        [0] { "" }
        [one] Updated { $links } link on { $pages ->
            [one] { $pages } page.
           *[other] { $pages } pages.
        }
       *[other] Updated { $links } links on { $pages ->
            [one] { $pages } page.
           *[other] { $pages } pages.
        }
    }
}{ $skipped ->
    [0] { "" }
    [one] { " " }{ $skipped } page with links could not be changed (read-only or in conflict).
   *[other] { " " }{ $skipped } pages with links could not be changed (read-only or in conflict).
}{ $unfixable ->
    [0] { "" }
    [one] { " " }{ $unfixable } link could not be updated.
   *[other] { " " }{ $unfixable } links could not be updated.
}
range-too-long = The page range is too long.
range-not-a-number = "{ $part }" is not a page number.
range-out-of-section = Page { $page } is not in this section (1 to { $count }).
range-backwards = "{ $piece }" runs backwards.
range-empty = Type the pages to print, for example 1-3, 5.
export-no-notebook = There is no notebook open.
export-no-page = There is no page to export.
export-no-pages-in-section = This section has no pages to export.

## OneNote export and format switch (PR 3.20)
onenote-report-title = Export Report
onenote-report-intro = OneNote cannot hold everything on these pages. They were written as close as the format allows:
markdown-report-intro = Markdown has no form for everything on these pages. This is what was left out, or kept in a form only NoteCraft reads:
onenote-report-none = Nothing was left out.
onenote-convert-title = Convert Notebook
onenote-convert-to-onenote = Convert this notebook ({ $pages } pages in { $sections } sections) to OneNote format? A backup is made first, and the Markdown files are kept in the notebook's .notecraft folder. OneNote cannot hold these items:
onenote-convert-to-markdown = Convert this notebook ({ $pages } pages in { $sections } sections) to a Markdown folder? A backup is made first, and the OneNote files are kept in the notebook's .notecraft folder.
onenote-convert-button = Convert
onenote-converted-title = Conversion Report
onenote-converted-intro = The notebook was converted. The items below could not be carried over exactly. A "Conversion report" page in the notebook lists them too.
onenote-converted-intro-no-page = The notebook was converted. The items below could not be carried over exactly.
onenote-converted-backup = Backup: { $path }
notebook-props-title = Notebook Properties
notebook-props-name = Display name
notebook-props-color = Color
notebook-props-location = Location
notebook-props-open-folder = Open Folder
notebook-props-no-folder = This notebook has no folder on disk.
notebook-props-contents = { $sections } sections, { $pages } pages
notebook-props-storage = Storage format
notebook-props-storage-markdown = A folder of Markdown pages.
notebook-props-storage-onenote = OneNote format. Pages are saved in the notebook's OneNote section files (.one).
notebook-props-storage-none = Not stored on disk.
backstage-notebook-properties = Notebook Properties...

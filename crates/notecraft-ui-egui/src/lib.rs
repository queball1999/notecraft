//! NoteCraft L6: the OneNote-style egui front end.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

mod a11y;
pub mod about;
mod agent;
#[cfg(test)]
mod agent_tests;
mod app_shell;
#[cfg(test)]
mod attach_tests;
pub mod bars;
pub mod canvas;
pub mod color;
mod customize_tags;
#[cfg(test)]
mod customize_tags_tests;
#[cfg(test)]
mod draw_tab_tests;
#[cfg(test)]
mod export_tests;
pub mod find_bar;
#[cfg(test)]
mod find_tests;
pub mod font_list;
mod history_panes;
#[cfg(test)]
mod history_tests;
mod i18n;
pub mod icons;
mod insert_table;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod markdown_export_tests;
mod missing_item;
pub mod nav;
mod notebook_props;
#[cfg(test)]
mod notebook_props_tests;
mod onenote_dialog;
#[cfg(test)]
mod onenote_export_tests;
#[cfg(test)]
mod onenote_import_tests;
pub mod picker;
mod print_dialog;
#[cfg(test)]
mod print_tests;
#[cfg(test)]
mod pseudo_tests;
#[cfg(test)]
mod qat_tests;
pub mod replay_bar;
#[cfg(test)]
mod replay_tests;
pub mod ribbon;
#[cfg(test)]
mod ribbon_fit_tests;
mod search_pane;
#[cfg(test)]
mod select_tests;
#[cfg(test)]
mod shape_tests;
pub mod shortcuts;
pub mod start;
pub mod status;
#[cfg(test)]
mod table_tests;
mod tag_summary_pane;
#[cfg(test)]
mod tag_summary_tests;
mod templates_pane;
pub mod themes;
pub mod toast;
#[cfg(test)]
mod touch_tests;
#[cfg(test)]
mod ui_parity_tests;
mod whats_new;
#[cfg(test)]
mod window_tests;
mod windows;

pub use about::AppInfo;
pub use app_shell::{regions, AppShell};
pub use picker::{FilePicker, NoPicker};
pub use print_dialog::{NoPrintHost, PrintHost};
pub use toast::Toasts;

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 6;

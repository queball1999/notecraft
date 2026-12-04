//! NoteCraft desktop app: opens the main window on wgpu and hosts the egui front end.
//!
//! Usage: `notecraft [--version] [--help] [--control <port>] [--perf-log] [--new-instance] [<notebook folder, page file, or notecraft:// link>]`
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]
// Release builds on Windows are GUI-subsystem binaries (no console window opens with the app;
// packaging/windows/package.ps1 checks this).
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod args;
mod clock;
mod control;
mod graphics;
mod logging;
mod perf;
mod picker;
mod prefs;
mod printing;
mod single;

use craft_settings::{Location, SaveStatus, SettingsStore};
use notecraft_engine::io::SessionIo;
use notecraft_ui_egui::font_list::FontList;
use notecraft_ui_egui::themes::OsFonts;
use notecraft_ui_egui::{AppInfo, AppShell};
use prefs::Prefs;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

/// Reverse-DNS app ID: window class on Linux, matches the desktop entry and icon names.
const APP_ID: &str = "io.github.queball1999.notecraft";

/// "NoteCraft <version> (<sha>, <date>)", as printed by --version.
fn version_line() -> String {
    format!(
        "NoteCraft {} ({}, {})",
        env!("CARGO_PKG_VERSION"),
        env!("NOTECRAFT_BUILD_SHA"),
        env!("NOTECRAFT_BUILD_DATE")
    )
}

/// Build and system details for the About page. Paths are the ones in use right now.
fn about_info(
    settings_dir: Option<&std::path::Path>,
    log_file: Option<&std::path::Path>,
) -> AppInfo {
    let dir_text = |p: &std::path::Path| p.display().to_string();
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        commit: env!("NOTECRAFT_BUILD_SHA").to_owned(),
        build_date: env!("NOTECRAFT_BUILD_DATE").to_owned(),
        profile: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .to_owned(),
        target: env!("NOTECRAFT_BUILD_TARGET").to_owned(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        settings_dir: settings_dir.map(dir_text),
        log_dir: log_file.and_then(std::path::Path::parent).map(dir_text),
    }
}

/// The user dictionary, in the settings folder: one word per line.
const USER_DICTIONARY: &str = "user-dictionary.txt";

fn read_user_words(path: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|text| text.lines().map(|l| l.trim().to_owned()).collect())
        .unwrap_or_default()
}

impl App {
    /// Open what a second launch handed over, then bring the window to the front.
    fn run_forwarded(&mut self, ctx: &egui::Context) {
        let Some(single) = &self.single else {
            return;
        };
        let mut handled = false;
        for _ in 0..single::PER_FRAME {
            let Some(request) = single.try_request() else {
                break;
            };
            handled = true;
            match request {
                single::Request::Url(url) => {
                    self.shell.open_url(&url);
                }
                single::Request::Path(path) => {
                    self.shell.open_path(&path);
                }
            }
        }
        if handled {
            single::bring_to_front(ctx);
        }
    }

    /// Write the user dictionary when "Add to Dictionary" changed it.
    fn save_user_dictionary(&mut self) {
        let revision = self.shell.session().user_dictionary_revision();
        let Some((path, saved)) = &mut self.user_dictionary else {
            return;
        };
        if *saved == revision {
            return;
        }
        *saved = revision;
        let mut text = self.shell.session().user_words().join("\n");
        text.push('\n');
        if let Err(e) = craft_atomic::atomic_write(path, text.as_bytes()) {
            tracing::warn!(error = %e, "saving the user dictionary failed");
        }
    }
}

struct App {
    shell: AppShell,
    store: SettingsStore<Prefs>,
    /// The UI test control channel, when started with `--control`.
    control: Option<control::Control>,
    /// Last settings save error already logged, so a failing disk is logged once, not per frame.
    logged_save_error: Option<String>,
    /// The user dictionary file, and the revision of the dictionary last written to it.
    user_dictionary: Option<(std::path::PathBuf, u64)>,
    /// Start-up and frame timing, when started with `--perf-log`.
    perf: Option<perf::PerfLog>,
    /// Listens for a second launch that hands over a path or link (not with `--control`).
    single: Option<single::Listener>,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(perf) = &mut self.perf {
            perf.frame_started(Instant::now());
        }
        // First, so a command from the control channel is in the session before the shell
        // installs the theme and the UI draws.
        if let Some(control) = &mut self.control {
            control.poll(ctx, &mut self.shell);
        }
        self.run_forwarded(ctx);
        self.shell.logic(ctx);

        // Remember the theme; commands change it in the session.
        let view = *self.shell.session().view();
        self.store.update(|p| {
            p.theme.observe(view.theme_preset, view.theme_mode);
            p.ribbon.observe(view.ribbon_layout, view.ribbon_show);
        });
        let recents = self.shell.session().recents();
        self.store.update(|p| p.recent.observe(recents));
        let colors = self.shell.recent_colors();
        self.store.update(|p| p.colors.observe(colors));
        let tools = self.shell.pen_tools();
        self.store.update(|p| p.draw.observe(tools));
        let tag_set = self.shell.tag_set();
        self.store.update(|p| p.tags.observe(tag_set));
        let rules = self.shell.default_rule_lines();
        self.store.update(|p| p.draw.observe_rules(rules));
        let ink_to_shape = self.shell.ink_to_shape();
        self.store
            .update(|p| p.draw.observe_ink_to_shape(ink_to_shape));
        let draw_with_touch = self.shell.draw_with_touch();
        self.store
            .update(|p| p.draw.observe_draw_with_touch(draw_with_touch));
        let (grid, guides) = (view.snap_to_grid, view.alignment_guides);
        self.store.update(|p| p.snap.observe(grid, guides));
        let update_links = self.shell.session().link_update_on_rename();
        self.store.update(|p| p.links.observe(update_links));
        let spelling = self.shell.session().spelling_enabled();
        self.store.update(|p| p.spelling.observe(spelling));
        let quick_access = self.shell.quick_access().to_vec();
        self.store.update(|p| p.quick_access.observe(&quick_access));
        let below = self.shell.quick_access_below();
        self.store.update(|p| p.quick_access.observe_below(below));
        self.save_user_dictionary();

        // Remember the window geometry; update() only marks the store dirty on a real change.
        let info = ctx.input(|i| i.viewport().clone());
        self.store.update(|p| p.window.observe(&info));
        let tick = self.store.tick(Instant::now());
        match &tick.status {
            SaveStatus::Failed(err) => {
                let msg = err.to_string();
                if self.logged_save_error.as_deref() != Some(msg.as_str()) {
                    tracing::warn!(error = %msg, "saving settings failed; retrying");
                    self.logged_save_error = Some(msg);
                }
            }
            _ => self.logged_save_error = None,
        }
        // eframe repaints only on input, so ask for one at the save deadline.
        if let Some(deadline) = tick.next_deadline {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }

        // Last, so it sees any CancelClose the app sends (craft-quit docs).
        craft_quit::on_close_request(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.ui(ui);
        if let Some(control) = &mut self.control {
            control.end_frame(ui.ctx());
        }
        if let Some(perf) = &mut self.perf {
            perf.frame_finished(Instant::now());
        }
    }

    fn on_exit(&mut self) {
        if let Some(perf) = &mut self.perf {
            perf.flush(Instant::now());
        }
        // Save every unsaved page before the settings and the process go.
        if let Some(notice) = self.shell.flush_unsaved() {
            // The window is closing, so there is no toast to show; the log says it.
            tracing::warn!("{notice}");
        }
        if let Some(control) = &self.control {
            control.shutdown();
        }
        if let Some(single) = &self.single {
            single.shutdown();
        }
        if let Err(e) = self.store.flush() {
            tracing::warn!(error = %e, "saving settings on exit failed");
        }
        tracing::info!("NoteCraft exiting");
        // macOS: end the process before eframe tears the window down; AppKit's Touch Bar
        // observer otherwise throws during the next display cycle (craft-quit docs).
        #[cfg(target_os = "macos")]
        std::process::exit(0);
    }
}

fn icon() -> Option<egui::IconData> {
    #[cfg(target_os = "macos")]
    let bytes = include_bytes!("../../../assets/app-icon/notecraft-macos-512.png");
    #[cfg(not(target_os = "macos"))]
    let bytes = include_bytes!(
        "../../../assets/app-icon/hicolor/256x256/apps/io.github.queball1999.notecraft.png"
    );
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(egui::IconData {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

fn open_settings() -> SettingsStore<Prefs> {
    // NOTECRAFT_NO_PREFS keeps settings in memory (agent and test runs); craft-settings also
    // honors NOTECRAFT_CONFIG_DIR.
    let location = if logging::no_prefs() {
        Location::Memory
    } else {
        Location::Auto
    };
    let (store, report) = SettingsStore::<Prefs>::open(location);
    if report.has_problems() {
        tracing::warn!(report = ?report, "settings loaded with problems; defaults used where needed");
    }
    store
}

fn main() -> eframe::Result<()> {
    let started = Instant::now();
    let (open, url, control_port, perf_log, new_instance) =
        match args::parse(std::env::args_os().skip(1)) {
            Ok(args::Cli::Version) => {
                // A closed stdout is not an error worth crashing over.
                let _ = writeln!(std::io::stdout(), "{}", version_line());
                return Ok(());
            }
            Ok(args::Cli::Help) => {
                let _ = write!(std::io::stdout(), "{}", args::USAGE);
                return Ok(());
            }
            Ok(args::Cli::Launch {
                open,
                url,
                control,
                perf_log,
                new_instance,
            }) => (open, url, control, perf_log, new_instance),
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "notecraft: {e}\n");
                let _ = write!(std::io::stderr(), "{}", args::USAGE);
                std::process::exit(2);
            }
        };
    let log_path = logging::init();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        build_sha = env!("NOTECRAFT_BUILD_SHA"),
        build_date = env!("NOTECRAFT_BUILD_DATE"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "NoteCraft starting"
    );
    match &log_path {
        Some(p) => tracing::info!(log = %p.display(), "file logging on"),
        None => tracing::info!("file logging off (NOTECRAFT_NO_PREFS or no settings folder)"),
    }

    let store = open_settings();
    // A second launch with a path or a link hands it to the running app and exits, as OneNote
    // does. Not with --new-instance or --control, and not without a settings folder (the
    // instance file lives there).
    let single_dir = store
        .dir()
        .filter(|_| !new_instance && control_port.is_none());
    if let (Some(dir), Some(request)) = (
        single_dir,
        single::request_for(open.as_deref(), url.as_deref()),
    ) {
        if single::forward(dir, &request, single::FORWARD_TIMEOUT) == single::Delivery::Delivered {
            tracing::info!("handed the request to the running NoteCraft; exiting");
            return Ok(());
        }
    }
    let about = about_info(store.dir(), log_path.as_deref());
    // The control token lives beside config.toml; with no settings folder (NOTECRAFT_NO_PREFS)
    // there is nowhere to put it, so refuse rather than listen without a way to log in.
    let control_dir = match (control_port, store.dir()) {
        (Some(port), Some(dir)) => Some((port, dir.to_path_buf())),
        (Some(_), None) => {
            let _ = writeln!(
                std::io::stderr(),
                "notecraft: --control needs a settings folder to hold control.token; \
                 unset NOTECRAFT_NO_PREFS or set NOTECRAFT_CONFIG_DIR"
            );
            std::process::exit(2);
        }
        (None, _) => None,
    };
    let window = store.get().window.clone();
    let theme = store.get().theme.clone();
    let ribbon = (store.get().ribbon.layout(), store.get().ribbon.show());
    let recents = store.get().recent.recents();
    let recent_colors = store.get().colors.recent.clone();
    let pen_tools = store.get().draw.tools();
    let tag_set = store.get().tags.tag_set();
    let default_rules = store.get().draw.default_rules().to_owned();
    let update_links = store.get().links.update_on_rename;
    let history = store.get().history.clone();
    let author = history.author_name(prefs::os_user().as_deref());
    let ink_to_shape = store.get().draw.ink_to_shape;
    let draw_with_touch = store.get().draw.draw_with_touch;
    let snap = store.get().snap.clone();
    let spelling = store.get().spelling.enabled;
    let quick_access = store.get().quick_access.commands.clone();
    let quick_access_below = store.get().quick_access.below_ribbon;
    let user_dictionary = store.dir().map(|dir| dir.join(USER_DICTIONARY));
    let user_words = user_dictionary
        .as_deref()
        .map(read_user_words)
        .unwrap_or_default();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("NoteCraft")
        .with_app_id(APP_ID)
        .with_inner_size(window.size())
        .with_min_inner_size(prefs::MIN_SIZE)
        .with_maximized(window.maximized)
        .with_drag_and_drop(true);
    if let Some(pos) = window.position() {
        viewport = viewport.with_position(pos);
    }
    if let Some(i) = icon() {
        viewport = viewport.with_icon(i);
    }
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    graphics::configure(&mut options);

    let mut pending = Some(store);
    let result = eframe::run_native(
        "NoteCraft",
        options,
        Box::new(move |cc| {
            if let Some(rs) = &cc.wgpu_render_state {
                let info = rs.adapter.get_info();
                tracing::info!(backend = ?info.backend, adapter = %info.name, "graphics ready");
                // The highlighter multiplies over the page through a paint callback.
                notecraft_ui_egui::canvas::install_multiply(&cc.egui_ctx, rs);
            }
            if let Err(e) = craft_quit::install_app_menu(&cc.egui_ctx, "NoteCraft") {
                tracing::warn!(error = %e, "macOS app menu not installed; Cmd+Q quits without asking");
            }
            let mut store = pending.take().ok_or("the app was already created")?;
            let ctx = cc.egui_ctx.clone();
            let font_list = FontList::scan_in_background(move || ctx.request_repaint());
            // Auto-save, the recovery journal (in the settings folder), page reads, and the
            // folder watcher; worker threads wake the UI to repaint.
            let wake_ctx = cc.egui_ctx.clone();
            let io = SessionIo::new(store.dir().map(|dir| dir.join("recovery")), move || {
                wake_ctx.request_repaint();
            });
            let mut shell = AppShell::empty()
                .with_fonts(OsFonts::load())
                .with_font_list(font_list)
                .with_picker(Box::new(picker::OsPicker))
                .with_print_host(std::rc::Rc::new(printing::CraftPrintHost::new(
                    cc.egui_ctx.clone(),
                )))
                .with_about(about)
                .with_window_app_id(APP_ID)
                .with_io(io);
            shell.set_theme(theme.preset(), theme.mode());
            shell.set_ribbon(ribbon.0, ribbon.1);
            shell.set_recents(recents);
            shell.set_recent_colors(recent_colors);
            shell.set_pen_tools(pen_tools);
            shell.set_tag_set(tag_set);
            // Page templates saved by the user live in the settings folder (docs/markdown.md
            // section 10).
            shell.set_templates_dir(store.dir().map(|dir| dir.join("templates")));
            shell.set_default_rule_lines(&default_rules);
            shell.set_link_update_on_rename(update_links);
            shell.set_history(
                history.keep as usize,
                history.interval_secs(),
                author.as_deref(),
            );
            shell.set_ink_to_shape(ink_to_shape);
            shell.set_draw_with_touch(draw_with_touch);
            shell.set_snap(snap.grid, snap.guides);
            shell.set_spelling(spelling, &user_words);
            shell.set_quick_access(quick_access);
            shell.set_quick_access_below(quick_access_below);
            shell.set_clock(clock::local());
            // A path on the command line wins; if it cannot open (the shell toasts why), or
            // none was given, reopen what was open last. With nothing recent, the start page
            // shows.
            let opened = open.as_deref().is_some_and(|path| shell.open_path(path));
            if !opened {
                shell.reopen_last();
            }
            // A notecraft:// link from the command line (the operating system passes one when
            // a link is clicked) opens its page over whatever opened.
            if let Some(url) = &url {
                shell.open_url(url);
            }
            // What's New opens on the first launch of each version, over whatever opened
            // (a path on the command line included, as in Office). Never with the test
            // control channel or without a settings folder to remember it in. The version is
            // recorded now, not at close, so a crash does not show it again.
            let allowed = control_dir.is_none() && store.dir().is_some();
            let mut shown = false;
            store.update(|p| {
                shown = p
                    .whats_new
                    .take_launch_slot(env!("CARGO_PKG_VERSION"), allowed);
            });
            if shown {
                shell.open_whats_new();
                if let Err(e) = store.flush() {
                    tracing::warn!(error = %e, "saving the What's New record failed");
                }
            }
            let control = match &control_dir {
                Some((port, dir)) => {
                    let control = control::Control::start(*port, dir, &cc.egui_ctx)?;
                    tracing::info!(addr = %control.addr(), "control channel listening");
                    Some(control)
                }
                None => None,
            };
            let single = match (store.dir(), control_dir.is_none()) {
                (Some(dir), true) => {
                    let wake_ctx = cc.egui_ctx.clone();
                    match single::Listener::start(dir, Arc::new(move || wake_ctx.request_repaint()))
                    {
                        Ok(listener) => Some(listener),
                        Err(e) => {
                            tracing::warn!(error = %e, "single-instance listener not started");
                            None
                        }
                    }
                }
                _ => None,
            };
            let perf = perf_log.then(|| perf::PerfLog::new(started));
            if let Some(perf) = &perf {
                perf.app_ready();
            }
            Ok(Box::new(App {
                shell,
                store,
                control,
                logged_save_error: None,
                user_dictionary: user_dictionary.map(|path| (path, 0)),
                perf,
                single,
            }))
        }),
    );
    if let Err(e) = &result {
        // Graphics that cannot start (no usable Vulkan or GL) end here with an exit code, not an abort.
        tracing::error!(error = %e, "NoteCraft could not start its window; see the lines above and docs/install.md");
    }
    result
}

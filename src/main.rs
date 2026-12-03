mod docx;
#[cfg(target_os = "macos")]
mod macos;

use docx::Doc;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Key, KeyboardShortcut, Modifiers};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};

const MIN_SIZE: f32 = 12.0;
const MAX_SIZE: f32 = 60.0;
const DEFAULT_SIZE: f32 = 24.0;

const SERIF: &str = "serif";
const SANS: &str = "sans";

fn main() -> eframe::Result {
    #[cfg(target_os = "macos")]
    macos::install_open_handler();
    let initial = std::env::args().nth(1).filter(|a| !a.starts_with("-psn")).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TinyWord")
            .with_inner_size([1100.0, 900.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "TinyWord",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, initial)))),
    )
}

struct Loaded {
    path: PathBuf,
    doc: Doc,
    edits: Vec<String>,
    dirty: bool,
}

impl Loaded {
    fn new(path: PathBuf, doc: Doc) -> Self {
        let edits = (0..doc.paragraph_count()).map(|i| doc.paragraph_text(i)).collect();
        Loaded { path, doc, edits, dirty: false }
    }
}

/// Result of a file dialog running in the background.
enum DialogDone {
    Open(PathBuf),
    SaveAs(PathBuf),
    Cancelled,
}

enum Pending {
    Close,
    Open(PathBuf),
}

struct App {
    file: Option<Loaded>,
    font_size: f32,
    serif: bool,
    status: String,
    pending: Option<Pending>,
    allow_close: bool,
    title: String,
    /// Set while a file dialog is open; its result arrives on this channel.
    dialog: Option<mpsc::Receiver<DialogDone>>,
}

impl App {
    fn new(cc: &eframe::CreationContext, initial: Option<PathBuf>) -> Self {
        install_fonts(&cc.egui_ctx);
        #[cfg(target_os = "macos")]
        macos::set_context(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let font_size = get("font_size")
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_SIZE)
            .clamp(MIN_SIZE, MAX_SIZE);
        let serif = get("serif").map(|s| s == "1").unwrap_or(true);

        let mut app = App {
            file: None,
            font_size,
            serif,
            status: String::new(),
            pending: None,
            allow_close: false,
            title: String::new(),
            dialog: None,
        };
        if let Some(p) = initial {
            app.open(p);
        }
        app
    }

    fn open(&mut self, path: PathBuf) {
        match Doc::open(&path) {
            Ok(doc) => {
                self.status = format!("{} paragraphs", doc.paragraph_count());
                self.file = Some(Loaded::new(path, doc));
            }
            Err(e) => self.status = e,
        }
    }

    fn request_open(&mut self, path: PathBuf) {
        if self.file.as_ref().is_some_and(|f| f.dirty) {
            self.pending = Some(Pending::Open(path));
        } else {
            self.open(path);
        }
    }

    /// Run a file dialog without blocking the UI. A blocking (modal) dialog
    /// would let macOS re-enter the window's event handling while we are still
    /// inside `update` (e.g. when the window is resized), which aborts the app.
    fn spawn_dialog<F>(&mut self, ctx: &egui::Context, fut: F, done: fn(PathBuf) -> DialogDone)
    where
        F: std::future::Future<Output = Option<rfd::FileHandle>> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = pollster::block_on(fut).map(|h| done(h.path().to_owned()));
            let _ = tx.send(result.unwrap_or(DialogDone::Cancelled));
            ctx.request_repaint();
        });
        self.dialog = Some(rx);
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let mut dlg = rfd::AsyncFileDialog::new().add_filter("Word document", &["docx"]);
        if let Some(dir) = self.file.as_ref().and_then(|f| f.path.parent()) {
            dlg = dlg.set_directory(dir);
        }
        self.spawn_dialog(ctx, dlg.pick_file(), DialogDone::Open);
    }

    fn save_as_dialog(&mut self, ctx: &egui::Context) {
        let Some(f) = &self.file else { return };
        if self.dialog.is_some() {
            return;
        }
        let name = f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut dlg = rfd::AsyncFileDialog::new().add_filter("Word document", &["docx"]).set_file_name(name);
        if let Some(dir) = f.path.parent() {
            dlg = dlg.set_directory(dir);
        }
        self.spawn_dialog(ctx, dlg.save_file(), DialogDone::SaveAs);
    }

    fn poll_dialog(&mut self) {
        let Some(rx) = &self.dialog else { return };
        let done = match rx.try_recv() {
            Ok(d) => d,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => DialogDone::Cancelled,
        };
        self.dialog = None;
        match done {
            DialogDone::Open(p) => self.request_open(p),
            DialogDone::SaveAs(p) => {
                self.save_to(p);
            }
            DialogDone::Cancelled => {}
        }
    }

    /// Save over the current file. Returns true on success.
    fn save(&mut self) -> bool {
        match &self.file {
            Some(f) => self.save_to(f.path.clone()),
            None => false,
        }
    }

    fn save_to(&mut self, dst: PathBuf) -> bool {
        let Some(f) = &mut self.file else { return false };
        match f.doc.save(&f.path, &dst) {
            Ok(doc) => {
                *f = Loaded::new(dst, doc);
                self.status = "Saved.".into();
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        let (open, save_as, save, bigger, smaller, reset) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&cmd(Key::O)),
                i.consume_shortcut(&cmd_shift(Key::S)),
                i.consume_shortcut(&cmd(Key::S)),
                i.consume_shortcut(&cmd(Key::Plus))
                    || i.consume_shortcut(&cmd(Key::Equals))
                    || i.consume_shortcut(&cmd_shift(Key::Equals)),
                i.consume_shortcut(&cmd(Key::Minus)),
                i.consume_shortcut(&cmd(Key::Num0)),
            )
        });
        if open {
            self.open_dialog(ctx);
        }
        if save_as {
            self.save_as_dialog(ctx);
        } else if save {
            self.save();
        }
        if bigger {
            self.font_size = (self.font_size + 2.0).min(MAX_SIZE);
        }
        if smaller {
            self.font_size = (self.font_size - 2.0).max(MIN_SIZE);
        }
        if reset {
            self.font_size = DEFAULT_SIZE;
        }

        #[allow(unused_mut)]
        let mut dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        #[cfg(target_os = "macos")]
        dropped.extend(macos::take_opened());
        if let Some(p) = dropped.into_iter().next() {
            self.request_open(p);
        }

        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.file.as_ref().is_some_and(|f| f.dirty)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Close);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if ui.button("Open…").on_hover_text("⌘O").clicked() {
                self.open_dialog(ui.ctx());
            }
            let has_file = self.file.is_some();
            if ui.add_enabled(has_file, egui::Button::new("Save")).on_hover_text("⌘S").clicked() {
                self.save();
            }
            if ui.add_enabled(has_file, egui::Button::new("Save As…")).on_hover_text("⇧⌘S").clicked() {
                self.save_as_dialog(ui.ctx());
            }
            ui.separator();
            if ui.button("A−").on_hover_text("Smaller text (⌘−)").clicked() {
                self.font_size = (self.font_size - 2.0).max(MIN_SIZE);
            }
            ui.label(format!("{:.0}", self.font_size));
            if ui.button("A+").on_hover_text("Larger text (⌘+)").clicked() {
                self.font_size = (self.font_size + 2.0).min(MAX_SIZE);
            }
            ui.separator();
            ui.selectable_value(&mut self.serif, true, "Serif");
            ui.selectable_value(&mut self.serif, false, "Sans");
            ui.separator();
            ui.label(egui::RichText::new(&self.status).weak());
        });
    }

    fn document(&mut self, ui: &mut egui::Ui) {
        let Some(f) = &mut self.file else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("Drop a .docx file here, or press ⌘O")
                        .size(self.font_size)
                        .weak(),
                );
            });
            return;
        };

        let size = self.font_size;
        let family = FontFamily::Name(if self.serif { SERIF } else { SANS }.into());
        let font = FontId::new(size, family);
        let color = ui.visuals().text_color();
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            let mut job = egui::text::LayoutJob::single_section(
                buf.as_str().to_owned(),
                egui::TextFormat { font_id: font.clone(), color, line_height: Some(size * 1.45), ..Default::default() },
            );
            job.wrap.max_width = wrap;
            ui.fonts(|fonts| fonts.layout_job(job))
        };

        let mut error = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let avail = ui.available_width();
            let col = (size * 34.0).min(avail - 32.0).max(100.0);
            let margin = ((avail - col) / 2.0).max(0.0);
            ui.add_space(size);
            for i in 0..f.edits.len() {
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut f.edits[i])
                            .id_salt(("para", i))
                            .frame(false)
                            .background_color(Color32::TRANSPARENT)
                            .desired_width(col)
                            .desired_rows(1)
                            .layouter(&mut layouter),
                    );
                    if resp.changed() {
                        match f.doc.apply_edit(i, &f.edits[i]) {
                            Ok(()) => f.dirty = true,
                            Err(e) => {
                                f.edits[i] = f.doc.paragraph_text(i);
                                error = Some(e);
                            }
                        }
                    }
                });
                ui.add_space(size * 0.5);
            }
            ui.add_space(size * 3.0);
        });
        if let Some(e) = error {
            self.status = e.to_string();
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut choice = None;
        egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading("Unsaved changes");
            ui.label("Do you want to save your changes?");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(0);
                }
                if ui.button("Don't Save").clicked() {
                    choice = Some(1);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    choice = Some(2);
                }
            });
        });
        let Some(choice) = choice else { return };
        let pending = self.pending.take().unwrap();
        if choice == 2 || (choice == 0 && !self.save()) {
            return;
        }
        match pending {
            Pending::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Pending::Open(p) => self.open(p),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_dialog();
        self.handle_shortcuts(ctx);

        let title = match &self.file {
            Some(f) => format!(
                "{}{} — TinyWord",
                if f.dirty { "● " } else { "" },
                f.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
            ),
            None => "TinyWord".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ctx, |ui| self.document(ui));
        self.confirm_dialog(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("font_size", self.font_size.to_string());
        storage.set_string("serif", if self.serif { "1" } else { "0" }.into());
    }
}

/// Load readable macOS system fonts; fall back to egui's built-in font if missing.
fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs.families[&FontFamily::Proportional].clone();
    for (family, path) in [
        (SERIF, "/System/Library/Fonts/Supplemental/Georgia.ttf"),
        (SANS, "/System/Library/Fonts/Supplemental/Verdana.ttf"),
    ] {
        let mut list = Vec::new();
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data.insert(family.into(), Arc::new(FontData::from_owned(bytes)));
            list.push(family.to_string());
        }
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(family.into()), list);
    }
    // Slightly larger UI text for the toolbar.
    ctx.set_fonts(defs);
    ctx.style_mut(|s| {
        for (_, font) in s.text_styles.iter_mut() {
            font.size *= 1.15;
        }
    });
}

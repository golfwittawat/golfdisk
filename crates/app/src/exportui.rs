//! Export pop-up (T-U7): pick data and format, then save a file or copy to the clipboard.

use crate::app::{tfmt, GolfDiskApp, Page};
use crate::popups::{modal, Popup};
use crate::{fonts, pages, widgets};
use eframe::egui;
use egui::RichText;
use golfdisk_core::export::{
    drives_table, dups_table, files_table, folders_table, network_table, sizes_table, to_clipboard,
    types_table, write_file, ExportOptions, Format, Table,
};
use golfdisk_core::filter::search;
use golfdisk_core::netdrive::list_net_drives;

/// What the user is choosing in the pop-up.
pub struct ExportDraft {
    /// false = the page being shown, true = every file of the scan.
    pub all_files: bool,
    /// Index into `FORMATS`.
    pub fmt: usize,
    /// Last result line: (ok, text).
    pub msg: Option<(bool, String)>,
}

impl ExportDraft {
    pub fn new() -> Self {
        Self {
            all_files: false,
            fmt: 0,
            msg: None,
        }
    }
}

impl Default for ExportDraft {
    fn default() -> Self {
        Self::new()
    }
}

/// Button order matches the mockup: file formats, then the clipboard (last).
const FORMATS: [&str; 6] = ["CSV", "HTML", "Text", "XML", "Excel (.xlsx)", ""];
const FILE_FORMATS: [Format; 5] = [
    Format::Csv,
    Format::Html,
    Format::Txt,
    Format::Xml,
    Format::Xlsx,
];

fn page_key(p: Page) -> &'static str {
    p.key()
}

/// The table for what the window shows now (or all files), `None` when the page has nothing to export.
fn build_table(app: &mut GolfDiskApp, all_files: bool) -> Option<Table> {
    let lang = app.settings.lang;
    let page = app.page;
    if page == Page::Drives && !all_files {
        return Some(drives_table(&app.drives, lang));
    }
    if page == Page::Network && !all_files {
        return Some(network_table(&list_net_drives(), lang));
    }
    let tree = app.scan.tree.clone()?;
    if all_files || page == Page::Search {
        let ids = if all_files {
            let mut v = search(&tree, 0, &golfdisk_core::filter::Filter::default());
            v.sort_by_key(|&i| std::cmp::Reverse(tree.node(i).size));
            v
        } else {
            app.search.shown_ids().to_vec()
        };
        return Some(files_table(&tree, &ids, lang));
    }
    match page {
        Page::Folders => Some(folders_table(&tree, app.folders.view_root, 1, lang)),
        Page::Types => Some(types_table(&pages::stats_for(app, &tree).types, lang)),
        Page::Sizes => Some(sizes_table(&pages::stats_for(app, &tree).sizes, lang)),
        Page::Dups => {
            let r = app.dups.result.as_ref()?;
            Some(dups_table(r, &app.dups.sources, lang))
        }
        _ => None,
    }
}

/// Returns the pop-up to keep open, if any.
pub fn show(app: &mut GolfDiskApp, ctx: &egui::Context, mut d: Box<ExportDraft>) -> Option<Popup> {
    let p = app.pal();
    let title = app.t("export.title");
    let page_name = app.t(page_key(app.page));
    let labels = [
        tfmt(&app.t("export.current_page"), &[&page_name]),
        app.t("export.all_files"),
    ];
    let t_data = app.t("export.data");
    let t_save = app.t("export.save_file");
    let t_clip = app.t("export.clipboard");
    let t_cancel = app.t("action.cancel");
    let has_scan = app.scan.tree.is_some();
    let mut fmts: Vec<String> = FORMATS.iter().map(|s| s.to_string()).collect();
    fmts[5] = t_clip.clone();
    let mut go = false;
    let mut cancel = false;
    let fmt_cell = std::cell::Cell::new(d.fmt);
    let draft = &mut *d;
    let close = modal(
        ctx,
        p,
        "popup_export",
        &title,
        |ui| {
            ui.set_max_width(560.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.label(
                RichText::new(&t_data)
                    .font(fonts::bold(13.0))
                    .color(p.ink_c()),
            );
            let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            if let Some(i) = widgets::segmented(ui, p, &refs, usize::from(draft.all_files)) {
                draft.all_files = i == 1 && has_scan;
            }
            let frefs: Vec<&str> = fmts.iter().map(String::as_str).collect();
            if let Some(i) = widgets::segmented(ui, p, &frefs, fmt_cell.get()) {
                fmt_cell.set(i);
            }
            if let Some((ok, text)) = &draft.msg {
                let c = if *ok { p.ok_c() } else { p.bad_c() };
                ui.label(RichText::new(text).font(fonts::semibold(13.0)).color(c));
            }
        },
        |ui| {
            let label = if fmt_cell.get() == 5 {
                &t_clip
            } else {
                &t_save
            };
            if widgets::primary_button(ui, p, label).clicked() {
                go = true;
            }
            if widgets::button(ui, p, &t_cancel).clicked() {
                cancel = true;
            }
        },
    );
    d.fmt = fmt_cell.get();
    #[cfg(feature = "test-hooks")]
    let mut th_out: Option<std::path::PathBuf> = None;
    #[cfg(feature = "test-hooks")]
    if let Some((f, out)) = app
        .scan
        .tree
        .is_some()
        .then(|| app.th.take_export())
        .flatten()
    {
        d.fmt = f;
        th_out = out;
        go = true;
    }
    if go {
        let table = build_table(app, d.all_files);
        d.msg = Some(match table {
            None => (false, app.t("export.nothing")),
            Some(t) => {
                let opts = ExportOptions {
                    lang: app.settings.lang,
                    unit: app.settings.unit,
                };
                let res = if d.fmt == 5 {
                    to_clipboard(&t).map(|()| None)
                } else {
                    let f = FILE_FORMATS[d.fmt];
                    let name = format!("GolfDisk-{}.{}", app.page.code(), f.ext());
                    let dialog = || {
                        rfd::FileDialog::new()
                            .set_file_name(&name)
                            .add_filter(FORMATS[d.fmt], &[f.ext()])
                            .save_file()
                    };
                    #[cfg(feature = "test-hooks")]
                    let picked = th_out.clone().or_else(dialog);
                    #[cfg(not(feature = "test-hooks"))]
                    let picked = dialog();
                    match picked {
                        Some(path) => write_file(&t, f, &path, &opts).map(|()| Some(path)),
                        None => Ok(None),
                    }
                };
                match res {
                    Ok(Some(path)) => {
                        (true, format!("{} {}", app.t("export.done"), path.display()))
                    }
                    Ok(None) if d.fmt == 5 => (true, app.t("export.done")),
                    Ok(None) => return Some(Popup::Export(d)),
                    Err(e) => (false, tfmt(&app.t("export.failed"), &[&e.to_string()])),
                }
            }
        });
    }
    if close || cancel {
        None
    } else {
        Some(Popup::Export(d))
    }
}

//! File operations from the screens: confirm pop-ups, background run, result pop-up.
//! Every change to a file goes through `golfdisk_core::ops::run_op` (logged, guarded).

use crate::app::{tfmt, GolfDiskApp};
use crate::popups::{modal, Popup};
use crate::{fonts, widgets};
use eframe::egui;
use egui::{Align, Layout, RichText};
use golfdisk_core::ops::{
    run_op, Collision, OpError, OpItem, OpKind, OpLog, OpReport, OpRequest, OpStatus,
};
use golfdisk_core::units::format_size;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// Rows listed in a confirm pop-up before it says "+N more".
const LIST_MAX: usize = 500;

/// What the user is about to do (the confirm / destination pop-up).
pub struct OpDraft {
    pub kind: OpKind,
    pub items: Vec<OpItem>,
    pub dest: String,
    pub collision: Collision,
    /// Shift was held when the delete was asked for: the pop-up starts in its red state.
    pub shift_open: bool,
}

pub struct ReportView {
    pub kind: OpKind,
    pub report: Option<OpReport>,
    pub error: Option<String>,
    /// The tree could not be updated in place; numbers on screen are stale.
    pub rescan: bool,
    /// `error` is a ready sentence, not a log-open failure.
    pub plain_error: bool,
}

pub enum OpMsg {
    Progress(usize, usize),
    Done(OpKind, Result<OpReport, OpError>),
}

#[derive(Default)]
pub struct OpRun {
    rx: Option<Receiver<OpMsg>>,
    cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
}

impl OpRun {
    pub fn is_running(&self) -> bool {
        self.rx.is_some()
    }
}

impl GolfDiskApp {
    pub fn ask_delete(&mut self, items: Vec<OpItem>, shift: bool) {
        if items.is_empty() || self.op.is_running() || self.refuse_while_searching() {
            return;
        }
        self.popup = Some(Popup::Op(Box::new(OpDraft {
            kind: OpKind::Recycle,
            items,
            dest: String::new(),
            collision: Collision::Skip,
            shift_open: shift,
        })));
    }

    pub fn ask_transfer(&mut self, kind: OpKind, items: Vec<OpItem>) {
        if items.is_empty() || self.op.is_running() || self.refuse_while_searching() {
            return;
        }
        self.popup = Some(Popup::Op(Box::new(OpDraft {
            kind,
            items,
            dest: String::new(),
            collision: Collision::Rename,
            shift_open: false,
        })));
    }

    /// The duplicate search holds the scan result; changing the tree under it would make every
    /// number on screen stale. Say so instead of starting.
    fn refuse_while_searching(&mut self) -> bool {
        if !self.dups.is_running() {
            return false;
        }
        self.popup = Some(Popup::Report(Box::new(ReportView {
            kind: OpKind::Recycle,
            report: None,
            error: Some(self.t("op.busy_dups")),
            rescan: false,
            plain_error: true,
        })));
        true
    }

    /// Items for scanned nodes (size from the scan so the log needs no extra walk).
    pub fn items_of(
        &self,
        ids: impl IntoIterator<Item = golfdisk_core::scan::NodeId>,
    ) -> Vec<OpItem> {
        let Some(t) = &self.scan.tree else {
            return Vec::new();
        };
        ids.into_iter()
            .map(|id| OpItem {
                path: t.path(id),
                size: Some(t.node(id).size),
            })
            .collect()
    }

    fn start_op(&mut self, req: OpRequest, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let ctx = ctx.clone();
        let kind = req.kind;
        self.op = OpRun {
            rx: Some(rx),
            cancel,
            done: 0,
            total: req.items.len(),
        };
        std::thread::spawn(move || {
            let result = match OpLog::open_default() {
                Err(e) => Err(OpError::LogUnavailable(e.to_string())),
                Ok(mut log) => {
                    let tx2 = tx.clone();
                    let ctx2 = ctx.clone();
                    run_op(&req, &mut log, &c2, &mut |d, t| {
                        let _ = tx2.send(OpMsg::Progress(d, t));
                        ctx2.request_repaint();
                    })
                }
            };
            let _ = tx.send(OpMsg::Done(kind, result));
            ctx.request_repaint();
        });
        self.popup = Some(Popup::Running);
    }

    /// Drain messages from the running operation. True when the screen should repaint.
    pub fn poll_op(&mut self) -> bool {
        let Some(rx) = &self.op.rx else {
            return false;
        };
        let mut done_msg = None;
        let mut changed = false;
        while let Ok(m) = rx.try_recv() {
            changed = true;
            match m {
                OpMsg::Progress(d, t) => {
                    self.op.done = d;
                    self.op.total = t;
                }
                OpMsg::Done(k, r) => done_msg = Some((k, r)),
            }
        }
        if let Some((kind, result)) = done_msg {
            self.op.rx = None;
            let view = match result {
                Ok(report) => {
                    let rescan = self.apply_report(&report);
                    ReportView {
                        kind,
                        report: Some(report),
                        error: None,
                        rescan,
                        plain_error: false,
                    }
                }
                Err(e) => ReportView {
                    kind,
                    report: None,
                    error: Some(e.to_string()),
                    rescan: false,
                    plain_error: false,
                },
            };
            self.popup = Some(Popup::Report(Box::new(view)));
        }
        changed
    }

    /// Take deleted/moved files out of the tree without rescanning. Returns true when that failed.
    fn apply_report(&mut self, report: &OpReport) -> bool {
        // The duplicate search keeps its own handle on the tree: drop it so the tree can change.
        let had_dups = self.dups.result.is_some();
        self.dups.reset();
        self.search.selected.clear();
        let mut stale = false;
        if let Some(arc) = &mut self.scan.tree {
            // A cancelled duplicate search lets go of the tree within moments; wait for it.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while Arc::strong_count(arc) > 1 && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            match Arc::get_mut(arc) {
                Some(t) => {
                    report.apply_to_tree(t);
                    self.scan.generation += 1;
                    self.folders.selected = None;
                }
                None => stale = true,
            }
        }
        if had_dups && !stale {
            if let Some(t) = self.scan.tree.clone() {
                let f = self.filter.filter.clone();
                self.dups.start(t, f);
            }
        }
        stale
    }
}

fn collision_label(app: &GolfDiskApp, c: Collision) -> String {
    app.t(match c {
        Collision::Skip => "op.skip",
        Collision::Rename => "op.rename",
        Collision::Overwrite => "op.overwrite",
    })
}

/// The confirm pop-up for delete / move / copy. Returns the pop-up to keep open, if any.
pub fn show_draft(
    app: &mut GolfDiskApp,
    ctx: &egui::Context,
    mut d: Box<OpDraft>,
) -> Option<Popup> {
    let p = app.pal();
    let unit = app.settings.unit;
    let total: u64 = d.items.iter().map(|i| i.size.unwrap_or(0)).sum();
    let is_delete = matches!(d.kind, OpKind::Recycle | OpKind::PermanentDelete);
    let shift_now = ctx.input(|i| i.modifiers.shift);
    let permanent = is_delete && (d.shift_open || shift_now);
    let n = d.items.len().to_string();
    let size = format_size(total, unit);
    let title = match (d.kind, permanent) {
        (OpKind::Move, _) => tfmt(&app.t("op.title_move"), &[&n, &size]),
        (OpKind::Copy, _) => tfmt(&app.t("op.title_copy"), &[&n, &size]),
        _ => tfmt(&app.t("op.title_delete"), &[&n, &size]),
    };
    let log_hint = tfmt(
        &app.t("op.log_hint"),
        &[&golfdisk_core::settings::logs_dir()
            .join("oplog-*.csv")
            .display()
            .to_string()],
    );
    let mut go = false;
    let mut cancel = false;
    let mut pick = false;
    let labels = [
        collision_label(app, Collision::Skip),
        collision_label(app, Collision::Rename),
        collision_label(app, Collision::Overwrite),
    ];
    let t_warn = app.t(if permanent {
        "op.warn_permanent"
    } else {
        "op.warn_recycle"
    });
    let t_shift = app.t("op.hint_shift");
    let t_dest = app.t("op.dest");
    let t_choose = app.t("op.choose_dest");
    let t_coll = app.t("op.collision");
    let t_more = app.t("op.more");
    let t_cancel = app.t("action.cancel");
    let go_label = match d.kind {
        OpKind::Move => app.t("op.do_move"),
        OpKind::Copy => app.t("op.do_copy"),
        _ if permanent => app.t("op.do_permanent"),
        _ => app.t("op.do_recycle"),
    };
    #[cfg(feature = "test-hooks")]
    if d.dest.is_empty() {
        if let Some(x) = &app.th.args.dest {
            d.dest = x.clone();
        }
    }
    let dest_ok = !d.dest.trim().is_empty();
    let draft = &mut *d;
    let close = modal(
        ctx,
        p,
        "popup_op",
        &title,
        |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            if is_delete {
                warn_box(ui, p, &t_warn, permanent);
                if !permanent {
                    warn_box(ui, p, &t_shift, true);
                }
            } else {
                ui.label(
                    RichText::new(&t_dest)
                        .font(fonts::bold(13.0))
                        .color(p.ink_c()),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.dest)
                            .desired_width(420.0)
                            .margin(egui::Margin::symmetric(10, 6)),
                    );
                    if widgets::button(ui, p, &t_choose).clicked() {
                        pick = true;
                    }
                });
                ui.label(
                    RichText::new(&t_coll)
                        .font(fonts::bold(13.0))
                        .color(p.ink_c()),
                );
                let sel = match draft.collision {
                    Collision::Skip => 0,
                    Collision::Rename => 1,
                    Collision::Overwrite => 2,
                };
                let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                if let Some(i) = widgets::segmented(ui, p, &refs, sel) {
                    draft.collision = [Collision::Skip, Collision::Rename, Collision::Overwrite][i];
                }
            }
            for it in draft.items.iter().take(LIST_MAX) {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(it.path.display().to_string())
                            .font(fonts::semibold(13.0))
                            .color(p.ink_c()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(s) = it.size {
                            ui.label(
                                RichText::new(format_size(s, unit))
                                    .font(fonts::semibold(13.0))
                                    .color(p.mute_c()),
                            );
                        }
                    });
                });
            }
            if draft.items.len() > LIST_MAX {
                ui.label(
                    RichText::new(tfmt(
                        &t_more,
                        &[&(draft.items.len() - LIST_MAX).to_string()],
                    ))
                    .font(fonts::semibold(13.0))
                    .color(p.mute_c()),
                );
            }
        },
        |ui| {
            let enabled = is_delete || dest_ok;
            ui.add_enabled_ui(enabled, |ui| {
                let clicked = if permanent {
                    widgets::danger_button(ui, p, &go_label).clicked()
                } else {
                    widgets::primary_button(ui, p, &go_label).clicked()
                };
                if clicked {
                    go = true;
                }
            });
            if widgets::button(ui, p, &t_cancel).clicked() {
                cancel = true;
            }
            ui.label(
                RichText::new(&log_hint)
                    .font(fonts::semibold(12.5))
                    .color(p.mute_c()),
            );
        },
    );
    if pick {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            d.dest = dir.display().to_string();
        }
    }
    #[cfg(feature = "test-hooks")]
    if app.auto_yes {
        go = true;
    }
    if go {
        let items = d.items.clone();
        let req = match d.kind {
            OpKind::Move | OpKind::Copy => {
                OpRequest::transfer(d.kind, items, PathBuf::from(d.dest.trim()), d.collision)
            }
            _ if permanent => OpRequest::permanent_delete(items, true),
            _ => OpRequest::recycle(items),
        };
        app.start_op(req, ctx);
        return app.popup.take();
    }
    if close || cancel {
        None
    } else {
        Some(Popup::Op(d))
    }
}

fn warn_box(ui: &mut egui::Ui, p: &crate::theme::Palette, text: &str, bad: bool) {
    let (fill, edge) = if bad {
        (p.tint(p.bad), p.bad_c())
    } else {
        (p.tint(p.warn), p.warn_c())
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, edge))
        .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_CTRL))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(text)
                    .font(fonts::semibold(13.0))
                    .color(p.ink_c()),
            );
        });
}

/// The pop-up shown while a batch runs. Returns true to keep it.
pub fn show_running(app: &mut GolfDiskApp, ctx: &egui::Context) -> bool {
    let p = app.pal();
    if !app.op.is_running() {
        return false;
    }
    let title = app.t("op.running");
    let line = tfmt(
        &app.t("op.progress"),
        &[&app.op.done.to_string(), &app.op.total.to_string()],
    );
    let frac = if app.op.total > 0 {
        app.op.done as f32 / app.op.total as f32
    } else {
        0.0
    };
    let t_stop = app.t("action.stop");
    let mut stop = false;
    modal(
        ctx,
        p,
        "popup_running",
        &title,
        |ui| {
            ui.label(
                RichText::new(&line)
                    .font(fonts::semibold(14.0))
                    .color(p.ink_c()),
            );
            let (r, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width().min(520.0), 9.0),
                egui::Sense::hover(),
            );
            widgets::meter(ui, p, r, frac, p.accent_c());
        },
        |ui| {
            if widgets::danger_button(ui, p, &t_stop).clicked() {
                stop = true;
            }
        },
    );
    if stop {
        app.op
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    true
}

/// Result pop-up. Returns true to keep it.
pub fn show_report(app: &mut GolfDiskApp, ctx: &egui::Context, v: &ReportView) -> bool {
    let p = app.pal();
    let unit = app.settings.unit;
    let title = app.t("op.report_title");
    let t_close = app.t("action.close");
    let summary = match &v.report {
        Some(r) => {
            let mut s = tfmt(
                &app.t("op.summary"),
                &[
                    &r.ok_count().to_string(),
                    &r.skipped_count().to_string(),
                    &r.failed_count().to_string(),
                    &format_size(r.bytes_ok(), unit),
                ],
            );
            if r.stopped_early {
                s.push_str(" · ");
                s.push_str(&app.t("op.stopped"));
            }
            s
        }
        None if v.plain_error => v.error.clone().unwrap_or_default(),
        None => tfmt(&app.t("op.log_failed"), &[v.error.as_deref().unwrap_or("")]),
    };
    let t_rescan = app.t("op.rescan");
    let bad = v.error.is_some() || v.report.as_ref().is_some_and(|r| r.failed_count() > 0);
    let mut closed = false;
    let close = modal(
        ctx,
        p,
        "popup_report",
        &title,
        |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            warn_box(ui, p, &summary, bad);
            if v.rescan {
                warn_box(ui, p, &t_rescan, false);
            }
            if let Some(r) = &v.report {
                for o in r
                    .outcomes
                    .iter()
                    .filter(|o| o.status != OpStatus::Ok)
                    .take(LIST_MAX)
                {
                    let why = match &o.status {
                        OpStatus::Skipped(w) | OpStatus::Failed(w) => w.as_str(),
                        OpStatus::Ok => "",
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(o.src.display().to_string())
                                .font(fonts::semibold(13.0))
                                .color(p.ink_c()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let c = if matches!(o.status, OpStatus::Failed(_)) {
                                p.bad_c()
                            } else {
                                p.mute_c()
                            };
                            ui.label(RichText::new(why).font(fonts::semibold(13.0)).color(c));
                        });
                    });
                }
            }
        },
        |ui| {
            if widgets::primary_button(ui, p, &t_close).clicked() {
                closed = true;
            }
        },
    );
    !(close || closed)
}

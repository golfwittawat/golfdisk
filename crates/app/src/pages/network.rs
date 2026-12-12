//! Network drives page (T-U7): mapped drives, disconnect, map a new one.
//! The password goes straight to Windows; it is never kept in settings or on disk.

use crate::app::GolfDiskApp;
use crate::popups::check_row;
use crate::{fonts, widgets};
use eframe::egui;
use egui::{Align, Layout, Margin, RichText};
use golfdisk_core::i18n::Lang;
use golfdisk_core::netdrive::{
    disconnect, free_letters, list_net_drives, map_drive, NetDrive, NetStatus,
};
use golfdisk_core::units::format_size;
use std::sync::mpsc::{channel, Receiver};

const SIDE_W: f32 = 320.0;
const GAP: f32 = 14.0;

enum NetMsg {
    List(Vec<NetDrive>, Vec<char>),
    /// Outcome of a map / disconnect: (ok, message).
    Done(bool, String),
}

pub struct NetState {
    list: Vec<NetDrive>,
    letters: Vec<char>,
    started: bool,
    rx: Option<Receiver<NetMsg>>,
    letter: Option<char>,
    remote: String,
    user: String,
    password: String,
    remember: bool,
    /// Last result line: (ok, text).
    msg: Option<(bool, String)>,
}

impl Default for NetState {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            letters: Vec::new(),
            started: false,
            rx: None,
            letter: None,
            remote: String::new(),
            user: String::new(),
            password: String::new(),
            remember: true,
            msg: None,
        }
    }
}

impl NetState {
    /// The first list has arrived.
    pub fn loaded(&self) -> bool {
        self.started && self.rx.is_none()
    }

    /// A list / map / disconnect is still running.
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn count(&self) -> usize {
        self.list.len()
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(NetMsg::List(list_net_drives(), free_letters()));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.started = true;
    }

    /// Map or disconnect on a worker thread, then reload the list.
    fn run(&mut self, ctx: &egui::Context, lang: Lang, job: Job) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match job {
                Job::Map {
                    letter,
                    remote,
                    user,
                    password,
                    remember,
                } => map_drive(
                    letter,
                    &remote,
                    (!user.is_empty()).then_some(user.as_str()),
                    (!password.is_empty()).then_some(password.as_str()),
                    remember,
                ),
                Job::Disconnect(letter) => disconnect(letter, false),
            };
            let _ = match result {
                Ok(()) => tx.send(NetMsg::Done(true, String::new())),
                Err(e) => tx.send(NetMsg::Done(false, e.message(lang))),
            };
            let _ = tx.send(NetMsg::List(list_net_drives(), free_letters()));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }

    /// Drain results. Returns true when a map/disconnect finished (drive list needs a reload).
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let mut finished = false;
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    NetMsg::List(l, letters) => {
                        self.list = l;
                        self.letters = letters;
                        if self.letter.is_none_or(|c| !self.letters.contains(&c)) {
                            self.letter = self.letters.last().copied();
                        }
                        finished = true;
                    }
                    NetMsg::Done(ok, text) => {
                        self.msg = Some((ok, text));
                        changed = true;
                    }
                }
            }
        }
        if finished {
            self.rx = None;
        }
        changed
    }
}

enum Job {
    Map {
        letter: char,
        remote: String,
        user: String,
        password: String,
        remember: bool,
    },
    Disconnect(char),
}

pub fn show(app: &mut GolfDiskApp, ui: &mut egui::Ui) {
    let p = app.pal();
    let ctx = ui.ctx().clone();
    let lang = app.settings.lang;
    let unit = app.settings.unit;
    if !app.net.started {
        app.net.refresh(&ctx);
    }
    if app.net.poll() {
        app.reload_drives(&ctx);
    }
    widgets::page_header(
        ui,
        p,
        &app.t("nav.network"),
        &app.t("page.network.sub"),
        |_| {},
    );

    let full = ui.available_rect_before_wrap();
    let left = egui::Rect::from_min_max(
        full.min,
        egui::pos2(full.right() - SIDE_W - GAP, full.bottom()),
    );
    let right = egui::Rect::from_min_max(egui::pos2(full.right() - SIDE_W, full.top()), full.max);
    let mut job: Option<Job> = None;

    ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
        widgets::card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new(app.t("net.mapped"))
                    .font(fonts::bold(15.0))
                    .color(p.ink_c()),
            );
            if app.net.list.is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(app.t("net.empty"))
                            .font(fonts::semibold(13.0))
                            .color(p.mute_c()),
                    );
                });
                ui.add_space(16.0);
            }
            for d in &app.net.list {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}:", d.letter))
                            .font(fonts::bold(14.0))
                            .color(p.ink_c()),
                    );
                    ui.label(
                        RichText::new(&d.remote)
                            .font(fonts::semibold(13.0))
                            .color(p.ink_c()),
                    );
                    let (txt, col) = match d.status {
                        NetStatus::Ok => (app.t("net.status_ok"), p.ok_c()),
                        NetStatus::Unavailable => (app.t("net.status_down"), p.bad_c()),
                    };
                    ui.label(RichText::new(txt).font(fonts::semibold(12.5)).color(col));
                    if let Some(dr) = app.drives.iter().find(|x| x.letter == d.letter && x.ready) {
                        ui.label(
                            RichText::new(format!(
                                "{} {}",
                                app.t("drive.free"),
                                format_size(dr.free, unit)
                            ))
                            .font(fonts::semibold(12.5))
                            .color(p.mute_c()),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, p, &app.t("net.disconnect")).clicked() {
                            job = Some(Job::Disconnect(d.letter));
                        }
                    });
                });
            }
        });
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
        widgets::card(p).show(ui, |ui| {
            ui.set_width(SIDE_W - 34.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new(app.t("net.new"))
                    .font(fonts::bold(15.0))
                    .color(p.ink_c()),
            );
            let lab = |ui: &mut egui::Ui, s: String| {
                ui.label(
                    RichText::new(s)
                        .font(fonts::semibold(13.0))
                        .color(p.dim_c()),
                );
            };
            lab(ui, app.t("net.letter"));
            let cur = app.net.letter.map_or(String::new(), |c| format!("{c}:"));
            egui::ComboBox::from_id_salt("net_letter")
                .selected_text(RichText::new(cur).font(fonts::semibold(13.5)))
                .width(SIDE_W - 34.0)
                .show_ui(ui, |ui| {
                    let letters = app.net.letters.clone();
                    for c in letters {
                        if ui
                            .selectable_label(app.net.letter == Some(c), format!("{c}:"))
                            .clicked()
                        {
                            app.net.letter = Some(c);
                        }
                    }
                });
            lab(ui, app.t("net.remote"));
            let wide = SIDE_W - 34.0;
            ui.add(
                egui::TextEdit::singleline(&mut app.net.remote)
                    .hint_text("\\\\server\\share")
                    .desired_width(wide)
                    .margin(Margin::symmetric(10, 6)),
            );
            lab(ui, app.t("net.user_optional"));
            ui.add(
                egui::TextEdit::singleline(&mut app.net.user)
                    .desired_width(wide)
                    .margin(Margin::symmetric(10, 6)),
            );
            lab(ui, app.t("net.password"));
            ui.add(
                egui::TextEdit::singleline(&mut app.net.password)
                    .password(true)
                    .desired_width(wide)
                    .margin(Margin::symmetric(10, 6)),
            );
            app.net.remember = check_row(ui, p, app.net.remember, &app.t("net.remember"));
            let busy = app.net.rx.is_some();
            ui.add_enabled_ui(!busy, |ui| {
                if widgets::primary_button(ui, p, &app.t("net.connect")).clicked() {
                    match (app.net.letter, app.net.remote.trim()) {
                        (Some(_), r) if !r.replace('/', "\\").starts_with("\\\\") => {
                            let _ = r;
                            app.net.msg = Some((false, app.t("net.bad_path")));
                        }
                        (Some(letter), r) if !r.is_empty() => {
                            job = Some(Job::Map {
                                letter,
                                remote: r.replace('/', "\\"),
                                user: app.net.user.trim().to_owned(),
                                password: std::mem::take(&mut app.net.password),
                                remember: app.net.remember,
                            });
                        }
                        _ => app.net.msg = Some((false, app.t("net.need_remote"))),
                    }
                }
            });
            if let Some((ok, text)) = &app.net.msg {
                let (t, c) = if *ok {
                    (app.t("net.done"), p.ok_c())
                } else {
                    (text.clone(), p.bad_c())
                };
                ui.label(RichText::new(t).font(fonts::semibold(12.5)).color(c));
            }
            ui.label(
                RichText::new(app.t("net.not_stored"))
                    .font(fonts::semibold(12.0))
                    .color(p.mute_c()),
            );
        });
    });

    #[cfg(feature = "test-hooks")]
    if job.is_none() && app.net.loaded() {
        if let Some((letter, remote)) = app.th.take_net_map() {
            job = Some(Job::Map {
                letter,
                remote,
                user: String::new(),
                password: String::new(),
                remember: false,
            });
        } else if let Some(letter) = app.th.take_net_disconnect() {
            job = Some(Job::Disconnect(letter));
        }
    }
    if let Some(j) = job {
        app.net.msg = None;
        app.net.run(&ctx, lang, j);
    }
}

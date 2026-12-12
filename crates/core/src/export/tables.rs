//! Ready-made tables for every page, so the window and the command line export the same thing.

use super::{Cell, ColKind, Column, Table};
use crate::category::ext_of;
use crate::drives::Drive;
use crate::dupes::{DupResult, DupSource};
use crate::i18n::{tr, Lang};
use crate::netdrive::{NetDrive, NetStatus};
use crate::scan::{NodeId, ScanTree};
use crate::stats::{CategoryRow, SizeRow, TypeRow};

fn col(lang: Lang, key: &str, kind: ColKind) -> Column {
    Column::new(tr(lang, key), kind)
}

pub fn drives_table(drives: &[Drive], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.drives"),
        vec![
            Column::new("", ColKind::Text),
            col(lang, "drive.label", ColKind::Text),
            col(lang, "drive.type", ColKind::Text),
            col(lang, "drive.fs", ColKind::Text),
            col(lang, "drive.total", ColKind::Bytes),
            col(lang, "drive.used", ColKind::Bytes),
            col(lang, "drive.free", ColKind::Bytes),
            col(lang, "drive.used_pct", ColKind::Percent),
            col(lang, "drive.cluster", ColKind::Bytes),
            col(lang, "drive.serial", ColKind::Text),
        ],
    );
    t.columns[0].header = "Drive".into();
    for d in drives {
        if d.ready {
            t.push(vec![
                Cell::text(format!("{}:", d.letter)),
                Cell::text(&d.label),
                Cell::text(tr(lang, d.kind.i18n_key())),
                Cell::text(&d.fs),
                Cell::Bytes(d.total),
                Cell::Bytes(d.used()),
                Cell::Bytes(d.free),
                Cell::Percent(d.used_pct()),
                Cell::Bytes(d.cluster_size as u64),
                Cell::text(d.serial_text()),
            ]);
        } else {
            t.push(vec![
                Cell::text(format!("{}:", d.letter)),
                Cell::text(tr(lang, "drive.unavailable")),
                Cell::text(tr(lang, d.kind.i18n_key())),
            ]);
        }
    }
    t
}

/// Sub-folders (and the "files in this folder" row) of `scope`, `depth` levels deep
/// (1 = only its direct children). Same order as on screen: biggest first.
pub fn folders_table(tree: &ScanTree, scope: NodeId, depth: u32, lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.folders"),
        vec![
            col(lang, "col.name", ColKind::Text),
            col(lang, "col.size", ColKind::Bytes),
            col(lang, "col.allocated", ColKind::Bytes),
            col(lang, "col.wasted", ColKind::Bytes),
            col(lang, "col.files", ColKind::Int),
            col(lang, "col.pct_parent", ColKind::Percent),
            col(lang, "col.modified", ColKind::Time),
        ],
    );
    fn walk(tree: &ScanTree, id: NodeId, level: u32, depth: u32, lang: Lang, t: &mut Table) {
        let parent_size = tree.node(id).size;
        let pct = |s: u64| crate::units::percent(s, parent_size);
        let indent = "  ".repeat(level as usize);
        let (fc, fs, fa) = tree.direct_files(id);
        for c in tree.live_children(id) {
            let n = tree.node(c);
            if !n.is_dir() {
                continue;
            }
            t.push(vec![
                Cell::text(format!("{indent}{}", n.name)),
                Cell::Bytes(n.size),
                Cell::Bytes(n.allocated),
                Cell::Bytes(n.wasted()),
                Cell::Int(n.files as i64),
                Cell::Percent(pct(n.size)),
                Cell::Time(n.modified),
            ]);
            if level + 1 < depth {
                walk(tree, c, level + 1, depth, lang, t);
            }
        }
        if fc > 0 {
            t.push(vec![
                Cell::text(format!("{indent}{}", tr(lang, "folder.files_here"))),
                Cell::Bytes(fs),
                Cell::Bytes(fa),
                Cell::Bytes(fa.saturating_sub(fs)),
                Cell::Int(fc as i64),
                Cell::Percent(pct(fs)),
                Cell::Empty,
            ]);
        }
    }
    walk(tree, scope, 0, depth.max(1), lang, &mut t);
    t
}

/// Files (the "find files" page): `ids` are file nodes, shown in the order given.
pub fn files_table(tree: &ScanTree, ids: &[NodeId], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.search"),
        vec![
            col(lang, "col.name", ColKind::Text),
            col(lang, "col.folder", ColKind::Text),
            col(lang, "col.size", ColKind::Bytes),
            col(lang, "col.allocated", ColKind::Bytes),
            col(lang, "col.wasted", ColKind::Bytes),
            col(lang, "col.type", ColKind::Text),
            col(lang, "col.modified", ColKind::Time),
            col(lang, "col.accessed", ColKind::Time),
        ],
    );
    for &id in ids {
        let n = tree.node(id);
        let folder = tree
            .path(id)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        t.push(vec![
            Cell::text(&*n.name),
            Cell::text(folder),
            Cell::Bytes(n.size),
            Cell::Bytes(n.allocated),
            Cell::Bytes(n.wasted()),
            Cell::text(ext_of(&n.name).to_lowercase()),
            Cell::Time(n.modified),
            Cell::Time(n.accessed),
        ]);
    }
    t
}

fn ext_label(ext: &str, lang: Lang) -> String {
    if ext.is_empty() {
        tr(lang, "types.no_ext").to_string()
    } else {
        ext.to_string()
    }
}

pub fn types_table(rows: &[TypeRow], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.types"),
        vec![
            col(lang, "col.ext", ColKind::Text),
            col(lang, "col.category", ColKind::Text),
            col(lang, "col.count", ColKind::Int),
            col(lang, "col.avg_size", ColKind::Bytes),
            col(lang, "col.size", ColKind::Bytes),
            col(lang, "col.allocated", ColKind::Bytes),
            col(lang, "col.wasted", ColKind::Bytes),
        ],
    );
    for r in rows {
        t.push(vec![
            Cell::text(ext_label(&r.ext, lang)),
            Cell::text(tr(lang, r.category.i18n_key())),
            Cell::Int(r.count as i64),
            Cell::Bytes(r.avg_size()),
            Cell::Bytes(r.size),
            Cell::Bytes(r.allocated),
            Cell::Bytes(r.wasted()),
        ]);
    }
    t
}

pub fn categories_table(rows: &[CategoryRow], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "export.title.categories"),
        vec![
            col(lang, "col.category", ColKind::Text),
            col(lang, "col.count", ColKind::Int),
            col(lang, "col.size", ColKind::Bytes),
            col(lang, "col.allocated", ColKind::Bytes),
            col(lang, "col.wasted", ColKind::Bytes),
        ],
    );
    for r in rows {
        t.push(vec![
            Cell::text(tr(lang, r.category.i18n_key())),
            Cell::Int(r.count as i64),
            Cell::Bytes(r.size),
            Cell::Bytes(r.allocated),
            Cell::Bytes(r.wasted()),
        ]);
    }
    t
}

pub fn sizes_table(rows: &[SizeRow], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.sizes"),
        vec![
            col(lang, "col.range", ColKind::Text),
            col(lang, "col.count", ColKind::Int),
            col(lang, "col.size", ColKind::Bytes),
            col(lang, "col.allocated", ColKind::Bytes),
        ],
    );
    for r in rows {
        t.push(vec![
            Cell::text(r.bucket.label()),
            Cell::Int(r.count as i64),
            Cell::Bytes(r.size),
            Cell::Bytes(r.allocated),
        ]);
    }
    t
}

/// One row per file in every group; the file that is kept is marked.
pub fn dups_table(result: &DupResult, sources: &[DupSource], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.dups"),
        vec![
            col(lang, "dup.group", ColKind::Int),
            col(lang, "dup.keeper", ColKind::Text),
            col(lang, "col.name", ColKind::Text),
            col(lang, "col.folder", ColKind::Text),
            col(lang, "col.size", ColKind::Bytes),
            col(lang, "col.allocated", ColKind::Bytes),
            col(lang, "col.modified", ColKind::Time),
        ],
    );
    for (gi, g) in result.groups.iter().enumerate() {
        for (fi, f) in g.files.iter().enumerate() {
            let tree = &sources[f.r.src as usize].tree;
            let path = tree.path(f.r.id);
            t.push(vec![
                Cell::Int(gi as i64 + 1),
                Cell::text(if fi == g.keeper { "✓" } else { "" }),
                Cell::text(tree.node(f.r.id).name.to_string()),
                Cell::text(
                    path.parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
                Cell::Bytes(f.size),
                Cell::Bytes(f.allocated),
                Cell::Time(f.modified),
            ]);
        }
    }
    t
}

pub fn network_table(rows: &[NetDrive], lang: Lang) -> Table {
    let mut t = Table::new(
        tr(lang, "nav.network"),
        vec![
            col(lang, "net.letter", ColKind::Text),
            col(lang, "net.remote", ColKind::Text),
            col(lang, "col.status", ColKind::Text),
            col(lang, "net.remembered", ColKind::Text),
        ],
    );
    for r in rows {
        let status = match r.status {
            NetStatus::Ok => "net.status.ok",
            NetStatus::Unavailable => "net.status.unavailable",
        };
        t.push(vec![
            Cell::text(format!("{}:", r.letter)),
            Cell::text(&r.remote),
            Cell::text(tr(lang, status)),
            Cell::text(if r.remembered { "✓" } else { "" }),
        ]);
    }
    t
}

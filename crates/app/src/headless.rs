//! `--export`: scan, build the table of one page, write it. No window. Read and export only.

use crate::cli::{Cli, ExportArg, PageArg};
use golfdisk_core::drives::list_drives;
use golfdisk_core::dupes::{start_find, DupCriteria, DupEvent, DupOptions, DupSource, KeepRule};
use golfdisk_core::export::{
    drives_table, dups_table, files_table, folders_table, network_table, sizes_table, to_clipboard,
    types_table, write_file, ExportOptions, Format, Table,
};
use golfdisk_core::filter::{search, Filter};
use golfdisk_core::netdrive::list_net_drives;
use golfdisk_core::scan::{scan_blocking, ScanOptions, ScanTree};
use golfdisk_core::settings::Settings;
use golfdisk_core::stats::analyze;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Exit codes: 0 ok, 1 failed while working, 2 bad arguments, 3 path not found.
pub fn run(cli: &Cli) -> i32 {
    let Some(export) = cli.export else {
        return 2;
    };
    let settings = Settings::load();
    let lang = cli.lang().unwrap_or(settings.lang);
    let opts = ExportOptions {
        lang,
        unit: settings.unit,
    };
    let page = cli.page.unwrap_or(PageArg::Folders);

    if export != ExportArg::Clip && cli.out.is_none() {
        eprintln!("--out <FILE> is required for this export format");
        return 2;
    }
    let fmt = match export {
        ExportArg::Csv => Some(Format::Csv),
        ExportArg::Html => Some(Format::Html),
        ExportArg::Txt => Some(Format::Txt),
        ExportArg::Xml => Some(Format::Xml),
        ExportArg::Xlsx => Some(Format::Xlsx),
        ExportArg::Clip => None,
    };

    let needs_scan = !matches!(page, PageArg::Drives | PageArg::Network);
    let tree: Option<Arc<ScanTree>> = if needs_scan {
        let Some(root) = &cli.scan else {
            eprintln!("--scan <PATH> is required for this page");
            return 2;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        match scan_blocking(
            std::path::Path::new(root),
            &ScanOptions::from(&settings.scan),
            &cancel,
        ) {
            Ok(Some(t)) => Some(Arc::new(t)),
            Ok(None) => return 1,
            Err(e) => {
                eprintln!("{e}");
                return 3;
            }
        }
    } else {
        None
    };

    let filter = Filter::default();
    let top = cli.top;
    let mut table = match build(page, tree.as_ref(), &filter, top, lang) {
        Ok(t) => t,
        Err(code) => return code,
    };
    if let Some(n) = top {
        table.rows.truncate(n);
    }

    let result = match fmt {
        Some(f) => write_file(
            &table,
            f,
            cli.out.as_deref().unwrap_or(std::path::Path::new("out")),
            &opts,
        ),
        None => to_clipboard(&table),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("export failed: {e}");
            1
        }
    }
}

fn build(
    page: PageArg,
    tree: Option<&Arc<ScanTree>>,
    filter: &Filter,
    top: Option<usize>,
    lang: golfdisk_core::i18n::Lang,
) -> Result<Table, i32> {
    Ok(match page {
        PageArg::Drives => drives_table(&list_drives(), lang),
        PageArg::Network => network_table(&list_net_drives(), lang),
        PageArg::About => return Err(2),
        PageArg::Folders => folders_table(tree.ok_or(2)?, 0, 1, lang),
        PageArg::Search => {
            let t = tree.ok_or(2)?;
            let mut ids = search(t, 0, filter);
            ids.sort_by_key(|&i| std::cmp::Reverse(t.node(i).size));
            if let Some(n) = top {
                ids.truncate(n);
            }
            files_table(t, &ids, lang)
        }
        PageArg::Types => types_table(&analyze(tree.ok_or(2)?, 0, filter, 20).types, lang),
        PageArg::Sizes => sizes_table(&analyze(tree.ok_or(2)?, 0, filter, 20).sizes, lang),
        PageArg::Dups => {
            let t = tree.ok_or(2)?;
            let sources = vec![DupSource {
                tree: t.clone(),
                scope: 0,
            }];
            let h = start_find(
                sources.clone(),
                filter.clone(),
                DupCriteria::default(),
                DupOptions::default(),
            );
            let mut result = None;
            for ev in h.events.iter() {
                match ev {
                    DupEvent::Done(r) => {
                        result = Some(*r);
                        break;
                    }
                    DupEvent::Cancelled | DupEvent::Failed(_) => return Err(1),
                    DupEvent::Progress(_) => {}
                }
            }
            let mut r = result.ok_or(1)?;
            r.apply_keep_rule(&KeepRule::Newest, &sources);
            dups_table(&r, &sources, lang)
        }
    })
}

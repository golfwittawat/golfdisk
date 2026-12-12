//! Thai / English UI text that belongs to the screens (owned by `ui`, CEO decision Q9).
//! One row per key: (key, Thai, English). Keys must not repeat keys in `i18n.rs`.
//! core wires this table into `i18n::tr` / `keys()`; its test checks both languages are filled.

pub const STRINGS: &[(&str, &str, &str)] = &[
    // About page
    ("about.built_with", "สร้างด้วย", "Built with"),
    ("about.cli", "บรรทัดคำสั่ง", "Command line"),
    (
        "about.data_out",
        "ข้อมูลที่ส่งออกนอกเครื่อง",
        "Data sent off this computer",
    ),
    ("about.libraries", "ไลบรารีที่ใช้", "Libraries used"),
    ("about.none", "ไม่มี", "None"),
    // Buttons and actions
    ("action.browse", "เลือกโฟลเดอร์", "Choose folder"),
    ("action.collapse_all", "ยุบทั้งหมด", "Collapse all"),
    ("action.expand_all", "ขยายทั้งหมด", "Expand all"),
    ("action.copy_to", "คัดลอกไป…", "Copy to…"),
    ("action.move_to", "ย้ายไป…", "Move to…"),
    ("action.delete_selected", "ลบที่เลือก", "Delete selected"),
    ("action.map_network", "แมปไดรฟ์เครือข่าย", "Map network drive"),
    // Columns
    ("col.category", "หมวด", "Category"),
    ("col.ext", "นามสกุล", "Extension"),
    // Duplicates page
    (
        "dup.delete_selected",
        "ลบที่เลือก ({0} ไฟล์ · {1})",
        "Delete selected ({0} files · {1})",
    ),
    (
        "dup.each_file",
        "{0} ไฟล์ · ไฟล์ละ {1}",
        "{0} files · {1} each",
    ),
    ("dup.files_in_groups", "ไฟล์ทั้งหมดในกลุ่ม", "Files in groups"),
    (
        "dup.need_criteria",
        "ติ๊กเงื่อนไขอย่างน้อย 1 ข้อ",
        "Tick at least one criterion",
    ),
    ("dup.reclaim_n", "คืนได้ {0}", "Reclaim {0}"),
    ("dup.rule.drive_order", "ลำดับไดรฟ์", "Drive order"),
    ("dup.stage.collecting", "รวบรวมไฟล์", "Collecting"),
    ("dup.stage.done", "เสร็จ", "Done"),
    ("dup.stage.full", "อ่านเต็มไฟล์", "Reading full files"),
    ("dup.stage.grouping", "จัดกลุ่ม", "Grouping"),
    ("dup.stage.partial", "อ่านหัว-ท้ายไฟล์", "Reading file ends"),
    ("dup.stage.verify", "ตรวจยืนยัน", "Verifying"),
    // Filter bar
    ("filter.preset_all", "ทั้งหมด", "All"),
    // Folder sizes page
    (
        "folder.chart_title",
        "สัดส่วนในโฟลเดอร์นี้",
        "Share in this folder",
    ),
    ("folder.total", "รวม", "Total"),
    ("level.n", "ชั้น {0}", "Level {0}"),
    // Drives page KPIs
    ("kpi.drive_count", "จำนวนไดรฟ์", "Drives"),
    ("kpi.free_total", "ว่างรวม", "Total free"),
    (
        "kpi.nearly_full",
        "ไดรฟ์ที่ใกล้เต็ม (≥ 90%)",
        "Nearly full (≥ 90%)",
    ),
    ("kpi.total", "ความจุรวม", "Total capacity"),
    // File operations (confirm, progress, result)
    (
        "op.title_delete",
        "ยืนยันการลบ {0} รายการ ({1})",
        "Confirm deleting {0} items ({1})",
    ),
    (
        "op.title_move",
        "ย้าย {0} รายการ ({1})",
        "Move {0} items ({1})",
    ),
    (
        "op.title_copy",
        "คัดลอก {0} รายการ ({1})",
        "Copy {0} items ({1})",
    ),
    (
        "op.warn_recycle",
        "ค่าเริ่มต้น: ย้ายลงถังขยะ (Recycle Bin) กู้คืนได้ · ทุกไฟล์ที่ลบจะถูกจดลง log",
        "Default: move to the Recycle Bin (recoverable) · every file is written to the log",
    ),
    (
        "op.warn_permanent",
        "กำลังจะลบถาวร กู้คืนไม่ได้ · ทุกไฟล์ที่ลบจะถูกจดลง log",
        "About to delete permanently, cannot be undone · every file is written to the log",
    ),
    (
        "op.hint_shift",
        "กด Shift ค้างตอนคลิก \"ลบ\" = ลบถาวร กู้คืนไม่ได้ (ปุ่มจะเป็นสีแดงให้เห็น)",
        "Hold Shift while clicking = delete permanently, cannot be undone (the button turns red)",
    ),
    ("op.log_hint", "log: {0}", "log: {0}"),
    ("op.do_recycle", "ย้ายลงถังขยะ", "Move to Recycle Bin"),
    ("op.do_permanent", "ลบถาวร", "Delete permanently"),
    ("op.do_move", "ย้าย", "Move"),
    ("op.do_copy", "คัดลอก", "Copy"),
    ("op.dest", "ปลายทาง", "Destination"),
    ("op.choose_dest", "เลือกโฟลเดอร์…", "Choose folder…"),
    (
        "op.busy_dups",
        "กำลังค้นไฟล์ซ้ำอยู่ รอให้เสร็จหรือกดหยุดก่อน แล้วค่อยลบ/ย้าย/คัดลอก",
        "A duplicate search is running. Wait for it or stop it first, then delete, move or copy",
    ),
    ("op.collision", "ถ้ามีชื่อซ้ำ", "If the name already exists"),
    ("op.skip", "ข้าม", "Skip"),
    ("op.rename", "เปลี่ยนชื่อ", "Rename"),
    ("op.overwrite", "เขียนทับ", "Overwrite"),
    ("op.more", "…และอีก {0} รายการ", "…and {0} more"),
    ("op.running", "กำลังทำงานกับไฟล์", "Working on files"),
    ("op.progress", "{0} / {1} รายการ", "{0} / {1} items"),
    ("op.report_title", "ผลการทำงาน", "Result"),
    (
        "op.summary",
        "สำเร็จ {0} · ข้าม {1} · ไม่สำเร็จ {2} · {3}",
        "Done {0} · skipped {1} · failed {2} · {3}",
    ),
    ("op.stopped", "หยุดก่อนครบ", "Stopped early"),
    (
        "op.log_failed",
        "เปิดไฟล์บันทึก (log) ไม่ได้ จึงไม่แตะไฟล์ใดเลย: {0}",
        "Could not open the log file, so no file was touched: {0}",
    ),
    (
        "op.rescan",
        "ตัวเลขบนจอยังไม่อัปเดต ให้สแกนใหม่",
        "Numbers on screen are not updated, scan again",
    ),
    // Network drives page
    (
        "net.bad_path",
        "ที่อยู่ต้องขึ้นต้นด้วย \\\\server\\share",
        "The path must look like \\\\server\\share",
    ),
    ("net.done", "ทำรายการสำเร็จ", "Done"),
    ("net.empty", "ยังไม่มีไดรฟ์เครือข่าย", "No network drives yet"),
    ("net.mapped", "ที่แมปอยู่", "Mapped drives"),
    (
        "net.need_remote",
        "ใส่ที่อยู่เครือข่ายก่อน",
        "Enter the network path first",
    ),
    ("net.new", "แมปไดรฟ์ใหม่", "Map a new drive"),
    (
        "net.not_stored",
        "รหัสส่งให้ Windows โดยตรง GolfDisk ไม่เก็บไว้",
        "The password goes straight to Windows; GolfDisk never stores it",
    ),
    ("net.status_down", "ใช้งานไม่ได้", "Unavailable"),
    ("net.status_ok", "เชื่อมต่อแล้ว", "Connected"),
    (
        "net.user_optional",
        "ชื่อผู้ใช้ (ไม่บังคับ)",
        "User name (optional)",
    ),
    (
        "page.network.sub",
        "แมป / ตัดการเชื่อมต่อไดรฟ์แชร์ (\\\\server\\share)",
        "Map or disconnect shared drives (\\\\server\\share)",
    ),
    // Export pop-up
    ("export.all_files", "ไฟล์ทั้งหมด", "All files"),
    (
        "export.current_page",
        "หน้าปัจจุบัน ({0})",
        "Current page ({0})",
    ),
    ("export.data", "ข้อมูล", "Data"),
    ("export.failed", "ส่งออกไม่สำเร็จ: {0}", "Export failed: {0}"),
    (
        "export.nothing",
        "หน้านี้ไม่มีข้อมูลให้ส่งออก (สแกนก่อน)",
        "Nothing to export on this page (scan first)",
    ),
    ("export.save_file", "บันทึกไฟล์…", "Save file…"),
    ("export.title", "ส่งออกผลสแกน", "Export scan result"),
    // Page subtitles
    (
        "page.drives.sub",
        "ฮาร์ดดิสก์ ไดรฟ์ถอดได้ และไดรฟ์เครือข่ายในเครื่องนี้",
        "Hard disks, removable and network drives on this computer",
    ),
    (
        "page.dups.sub",
        "ใช้ไฟล์จากผลสแกนล่าสุด · ระบบติ๊กเก็บไว้ 1 ไฟล์ต่อกลุ่มให้อัตโนมัติ",
        "Uses the last scan · one file per group is kept automatically",
    ),
    (
        "page.folders.sub",
        "ต้นไม้โฟลเดอร์เรียงตามขนาด · ดับเบิลคลิกเพื่อเจาะลง",
        "Folder tree sorted by size · double-click to drill in",
    ),
    (
        "page.search.sub",
        "ไฟล์ทั้งหมดจากผลสแกนล่าสุด เรียงตามขนาด · เลือกหลายไฟล์แล้วลบ/ย้าย/คัดลอกได้",
        "All files from the last scan, sorted by size · select several to delete, move or copy",
    ),
    (
        "page.sizes.sub",
        "จำนวนไฟล์และพื้นที่รวมในแต่ละช่วงขนาด",
        "File count and total space in each size range",
    ),
    ("page.sizes.title", "ช่วงขนาดไฟล์", "File size ranges"),
    (
        "page.types.sub",
        "สถิติตามนามสกุล · คลิกแถวเพื่อดูไฟล์ชนิดนั้นในหน้าค้นหา",
        "Stats by extension · click a row to see those files in Search",
    ),
    // Search page
    ("search.placeholder", "ค้นชื่อไฟล์…", "Search file name…"),
    // Settings pop-up
    (
        "settings.confirm_delete",
        "ถามยืนยันก่อนลบ/ย้ายทุกครั้ง",
        "Always ask before deleting or moving",
    ),
    ("settings.data_folder", "โฟลเดอร์ข้อมูล", "Data folder"),
    ("settings.delete_section", "การลบไฟล์", "Deleting files"),
    (
        "settings.follow_junctions",
        "ตาม junction / symlink",
        "Follow junctions / symlinks",
    ),
    (
        "settings.include_hidden",
        "รวมไฟล์ซ่อน",
        "Include hidden files",
    ),
    (
        "settings.recycle_default",
        "ลบไฟล์ = ย้ายลงถังขยะเป็นค่าเริ่มต้น (กด Shift = ลบถาวร)",
        "Delete = send to Recycle Bin by default (hold Shift = permanent)",
    ),
    ("settings.scan_section", "การสแกน", "Scanning"),
    (
        "settings.skip_system",
        "ข้ามโฟลเดอร์ระบบ (Windows, $Recycle.Bin, System Volume Information)",
        "Skip system folders (Windows, $Recycle.Bin, System Volume Information)",
    ),
    // Size ranges and file types pages
    (
        "sizes.chart_title",
        "จำนวนไฟล์ตามช่วงขนาด",
        "File count by size range",
    ),
    ("types.by_category", "ขนาดตามหมวด", "Size by category"),
    ("types.no_ext", "(ไม่มีนามสกุล)", "(no extension)"),
    // Status bar and empty state
    (
        "state.no_scan",
        "ยังไม่มีผลสแกน — เลือกไดรฟ์แล้วกดสแกน",
        "No scan yet — choose a drive and press Scan",
    ),
    ("status.scan_done", "สแกนเสร็จ", "Scan complete"),
];

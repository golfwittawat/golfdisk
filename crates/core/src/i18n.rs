//! Thai / English UI text. One table, one key per row, both languages required.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Th,
    En,
}

impl Lang {
    pub fn toggled(self) -> Lang {
        match self {
            Lang::Th => Lang::En,
            Lang::En => Lang::Th,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::Th => "th",
            Lang::En => "en",
        }
    }
    pub fn from_code(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().as_str() {
            "th" => Some(Lang::Th),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

/// Look up `key`. Unknown key returns the key itself (visible, never panics).
pub fn tr(lang: Lang, key: &str) -> &str {
    for (k, th, en) in crate::i18n_strings::STRINGS.iter().chain(TABLE.iter()) {
        if *k == key {
            return match lang {
                Lang::Th => th,
                Lang::En => en,
            };
        }
    }
    key
}

/// All keys (for tests and tooling).
pub fn keys() -> impl Iterator<Item = &'static str> {
    crate::i18n_strings::STRINGS
        .iter()
        .chain(TABLE.iter())
        .map(|(k, _, _)| *k)
}

/// Replace `{0}`, `{1}`... in `template` with `args`.
pub fn fmt(template: &str, args: &[&str]) -> String {
    let mut out = template.to_string();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), a);
    }
    out
}

/// (key, thai, english). Keys must be unique (checked by a test).
/// To add text: append a row here -- ui asks core by message.
static TABLE: &[(&str, &str, &str)] = &[
    (
        "about.local_only",
        "ไม่ส่งข้อมูลออกนอกเครื่อง",
        "No data leaves this computer",
    ),
    ("about.title", "เกี่ยวกับ", "About"),
    ("about.version", "เวอร์ชัน", "Version"),
    ("action.cancel", "ยกเลิก", "Cancel"),
    ("action.close", "ปิด", "Close"),
    ("action.copy", "คัดลอก", "Copy"),
    ("action.copy_path", "คัดลอก path", "Copy path"),
    ("action.delete", "ลบ", "Delete"),
    ("action.export", "ส่งออก", "Export"),
    ("action.move", "ย้าย", "Move"),
    ("action.ok", "ตกลง", "OK"),
    ("action.open", "เปิด", "Open"),
    ("action.open_explorer", "เปิดใน Explorer", "Open in Explorer"),
    ("action.refresh", "รีเฟรช", "Refresh"),
    ("action.save", "บันทึก", "Save"),
    ("action.scan", "สแกน", "Scan"),
    ("action.scan_drive", "สแกนไดรฟ์นี้", "Scan this drive"),
    ("action.select_all", "เลือกทั้งหมด", "Select all"),
    ("action.stop", "หยุด", "Stop"),
    ("col.accessed", "เข้าถึงล่าสุด", "Accessed"),
    ("col.allocated", "ใช้จริง", "On disk"),
    ("col.avg_size", "ขนาดเฉลี่ย", "Avg size"),
    ("col.bar", "แถบ", "Bar"),
    ("col.count", "จำนวน", "Count"),
    ("col.files", "ไฟล์", "Files"),
    ("col.folder", "โฟลเดอร์", "Folder"),
    ("col.modified", "แก้ไขล่าสุด", "Modified"),
    ("col.name", "ชื่อ", "Name"),
    ("col.pct_parent", "% ของแม่", "% of parent"),
    ("col.size", "ขนาด", "Size"),
    ("col.type", "ชนิด", "Type"),
    ("col.wasted", "สูญเปล่า", "Wasted"),
    (
        "app.tagline",
        "ส่องพื้นที่ดิสก์ · หาไฟล์ใหญ่ · เคลียร์ไฟล์ซ้ำ",
        "See disk usage · find big files · clear duplicates",
    ),
    ("nav.group.analyze", "วิเคราะห์ไฟล์", "Analyze files"),
    ("nav.group.overview", "ภาพรวม", "Overview"),
    ("nav.group.system", "เครือข่ายและระบบ", "Network & system"),
    ("col.path", "path", "Path"),
    ("col.range", "ช่วงขนาด", "Size range"),
    ("col.status", "สถานะ", "Status"),
    ("drive.used_pct", "% ใช้", "% used"),
    ("dup.group", "กลุ่ม", "Group"),
    ("export.title.categories", "หมวดไฟล์", "File categories"),
    ("kind.file", "ไฟล์", "File"),
    ("kind.folder", "โฟลเดอร์", "Folder"),
    ("net.remembered", "จำไว้", "Remembered"),
    ("net.status.ok", "ใช้งานได้", "OK"),
    ("net.status.unavailable", "ไม่พร้อมใช้งาน", "Unavailable"),
    ("cat.archive", "บีบอัด", "Archives"),
    ("cat.audio", "เสียง", "Audio"),
    ("cat.code", "โค้ด", "Code"),
    ("cat.document", "เอกสาร", "Documents"),
    ("cat.image", "รูปภาพ", "Images"),
    ("cat.other", "อื่นๆ", "Other"),
    ("cat.program", "โปรแกรม", "Programs"),
    ("cat.video", "วิดีโอ", "Videos"),
    (
        "confirm.delete_body",
        "รายการต่อไปนี้จะถูกลบ",
        "These items will be deleted",
    ),
    (
        "confirm.delete_permanent",
        "ลบถาวร กู้คืนไม่ได้",
        "Delete permanently - cannot be undone",
    ),
    ("confirm.delete_recycle", "ลงถังขยะ", "Move to Recycle Bin"),
    (
        "confirm.hold_shift",
        "กด Shift ค้างเพื่อลบถาวร",
        "Hold Shift to delete permanently",
    ),
    ("drive.cluster", "Cluster", "Cluster"),
    ("drive.free", "ว่าง", "Free"),
    ("drive.fs", "ระบบไฟล์", "File system"),
    ("drive.label", "ป้ายชื่อ", "Label"),
    ("drive.serial", "Serial", "Serial"),
    ("drive.total", "ความจุ", "Capacity"),
    ("drive.type", "ชนิด", "Type"),
    ("drive.type.cdrom", "แผ่นซีดี/ดีวีดี", "CD/DVD"),
    ("drive.type.fixed", "ดิสก์ในเครื่อง", "Local disk"),
    ("drive.type.network", "เครือข่าย", "Network"),
    ("drive.type.ram", "แรมดิสก์", "RAM disk"),
    ("drive.type.removable", "ถอดได้", "Removable"),
    ("drive.type.unknown", "ไม่ทราบ", "Unknown"),
    ("drive.unavailable", "ไดรฟ์ไม่พร้อมใช้งาน", "Drive not ready"),
    ("drive.used", "ใช้แล้ว", "Used"),
    ("dup.case_sensitive", "ตัวพิมพ์ต้องตรง", "Case sensitive"),
    ("dup.criteria", "เงื่อนไขไฟล์ซ้ำ", "Duplicate criteria"),
    ("dup.groups", "กลุ่มซ้ำ", "Duplicate groups"),
    ("dup.keeper", "เก็บไว้", "Keep"),
    ("dup.keeper_rule", "กฎเลือกเก็บ", "Keep rule"),
    ("dup.reclaimable", "พื้นที่ที่คืนได้", "Reclaimable"),
    ("dup.rule.newest", "ใหม่สุด", "Newest"),
    ("dup.rule.oldest", "เก่าสุด", "Oldest"),
    ("dup.rule.shortest_path", "path สั้นสุด", "Shortest path"),
    ("dup.same_content", "เนื้อหาเหมือนกัน", "Same content"),
    ("dup.same_date", "วันที่เหมือนกัน", "Same date"),
    ("dup.same_name", "ชื่อเหมือนกัน", "Same name"),
    ("dup.same_size", "ขนาดเท่ากัน", "Same size"),
    ("dup.search", "ค้นหาไฟล์ซ้ำ", "Find duplicates"),
    ("dup.similar_name", "ชื่อคล้ายกัน", "Similar name"),
    ("dup.skip_empty", "ข้ามไฟล์ว่าง", "Skip empty files"),
    ("err.access_denied", "ไม่มีสิทธิ์เข้าถึง", "Access denied"),
    ("err.cancelled", "ยกเลิกแล้ว", "Cancelled"),
    ("err.file_in_use", "ไฟล์ถูกใช้งานอยู่", "File is in use"),
    ("err.not_found", "ไม่พบ path", "Path not found"),
    ("export.clipboard", "คลิปบอร์ด", "Clipboard"),
    ("export.done", "ส่งออกแล้ว", "Exported"),
    ("filter.hidden", "ไฟล์ซ่อน", "Hidden files"),
    ("filter.max_size", "ขนาดสูงสุด", "Max size"),
    ("filter.min_size", "ขนาดต่ำสุด", "Min size"),
    ("filter.modified_after", "แก้ไขหลัง", "Modified after"),
    ("filter.modified_before", "แก้ไขก่อน", "Modified before"),
    ("filter.name_contains", "ชื่อมีข้อความ", "Name contains"),
    ("filter.preset", "ชุดสำเร็จรูป", "Preset"),
    ("filter.subfolders", "รวมโฟลเดอร์ย่อย", "Include subfolders"),
    (
        "filter.wildcard",
        "wildcard เช่น *.jpg;*.png",
        "Wildcard e.g. *.jpg;*.png",
    ),
    (
        "folder.files_here",
        "(ไฟล์ในโฟลเดอร์นี้)",
        "(files in this folder)",
    ),
    ("lang.name", "ไทย", "English"),
    ("nav.drives", "ไดรฟ์", "Drives"),
    ("nav.dups", "ไฟล์ซ้ำ", "Duplicates"),
    ("nav.folders", "ขนาดโฟลเดอร์", "Folder sizes"),
    ("nav.network", "ไดรฟ์เครือข่าย", "Network drives"),
    ("nav.search", "ค้นหาไฟล์", "Find files"),
    ("nav.sizes", "ช่วงขนาด", "Size ranges"),
    ("nav.types", "ชนิดไฟล์", "File types"),
    ("net.connect", "แมปไดรฟ์", "Map drive"),
    ("net.disconnect", "ตัดการเชื่อมต่อ", "Disconnect"),
    ("net.letter", "อักษรไดรฟ์", "Drive letter"),
    ("net.password", "รหัสผ่าน", "Password"),
    ("net.remember", "จำไว้ตอนล็อกอิน", "Reconnect at sign-in"),
    ("net.remote", "ที่อยู่เครือข่าย", "Network path"),
    ("net.user", "ผู้ใช้", "User"),
    ("settings.language", "ภาษา", "Language"),
    ("settings.theme", "ธีม", "Theme"),
    ("settings.title", "ตั้งค่า", "Settings"),
    ("settings.units", "หน่วยแสดงผล", "Display unit"),
    ("status.elapsed", "เวลา", "Elapsed"),
    ("status.files", "ไฟล์", "Files"),
    ("status.folders", "โฟลเดอร์", "Folders"),
    ("status.idle", "พร้อม", "Ready"),
    ("status.items", "รายการ", "Items"),
    ("status.scanning", "กำลังสแกน", "Scanning"),
    ("status.skipped", "ข้าม", "Skipped"),
    ("theme.dark", "มืด", "Dark"),
    ("theme.light", "สว่าง", "Light"),
    ("unit.auto", "อัตโนมัติ", "Auto"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn keys_unique() {
        let mut seen = HashSet::new();
        for (k, _, _) in crate::i18n_strings::STRINGS.iter().chain(TABLE.iter()) {
            assert!(seen.insert(*k), "duplicate key {k}");
        }
    }

    #[test]
    fn every_key_has_both_languages() {
        for (k, th, en) in crate::i18n_strings::STRINGS.iter().chain(TABLE.iter()) {
            assert!(!th.trim().is_empty(), "{k}: empty th");
            assert!(!en.trim().is_empty(), "{k}: empty en");
        }
        assert_eq!(
            keys().count(),
            TABLE.len() + crate::i18n_strings::STRINGS.len()
        );
    }

    #[test]
    fn lookup_and_fallback() {
        assert_eq!(tr(Lang::Th, "action.scan"), "สแกน");
        assert_eq!(tr(Lang::En, "action.scan"), "Scan");
        assert_eq!(tr(Lang::En, "no.such.key"), "no.such.key");
    }

    #[test]
    fn fmt_args() {
        assert_eq!(fmt("{0} of {1}", &["3", "9"]), "3 of 9");
    }

    #[test]
    fn lang_codes() {
        assert_eq!(Lang::from_code("EN"), Some(Lang::En));
        assert_eq!(Lang::from_code("xx"), None);
        assert_eq!(Lang::Th.toggled(), Lang::En);
    }
}

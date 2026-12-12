//! Not a real test: builds the SAMPLE folder used for the user-guide pictures (T-Q5 guide set).
//! Run:  GOLFDISK_GUIDE_DIR=<empty folder> cargo test -p golfdisk-core --test guide_sample -- --ignored
//! Thai names, identical copies, every size range up to a few MB, many file types, spread-out dates.
//! Everything is invented: no real company data goes into the guide.
#![cfg(windows)]

mod common;
use common::*;
use std::fs::OpenOptions;
use std::path::Path;
use std::time::{Duration, SystemTime};

fn stamp(p: &Path, days_ago: u64) {
    let f = OpenOptions::new().write(true).open(p).unwrap();
    let t = SystemTime::now() - Duration::from_secs(days_ago * 86_400 + 3_600 * (days_ago % 23));
    f.set_modified(t).unwrap();
}

fn put(root: &Path, rel: &str, seed: u64, len: usize, days: u64) {
    let p = root.join(rel);
    write_file(&p, &bytes(seed, len));
    stamp(&p, days);
}

#[test]
#[ignore]
fn build_guide_sample() {
    let dir =
        std::env::var("GOLFDISK_GUIDE_DIR").expect("set GOLFDISK_GUIDE_DIR to an empty folder");
    let root = Path::new(&dir);
    assert!(
        !root.exists() || std::fs::read_dir(root).unwrap().next().is_none(),
        "GOLFDISK_GUIDE_DIR must be empty or missing"
    );
    let kb = 1024usize;
    let mb = 1024 * kb;

    // photos and video (big), with duplicate copies in other folders
    put(
        root,
        "รูปภาพ/งานสัมมนา/หมู่คณะ_2569.jpg",
        1,
        3 * mb + 200 * kb,
        20,
    );
    put(
        root,
        "รูปภาพ/งานสัมมนา/หมู่คณะ_2569 (1).jpg",
        1,
        3 * mb + 200 * kb,
        20,
    );
    put(root, "รูปภาพ/สำรอง/หมู่คณะ_2569.jpg", 1, 3 * mb + 200 * kb, 20);
    put(root, "รูปภาพ/สินค้า/โลโก้.png", 2, 640 * kb, 90);
    put(root, "รูปภาพ/สินค้า/โลโก้_เก่า.png", 3, 640 * kb, 400);
    put(root, "รูปภาพ/สินค้า/banner_สงกรานต์.psd", 4, 9 * mb, 150);
    for i in 0..12 {
        put(
            root,
            &format!("รูปภาพ/ทริป/IMG_{:04}.jpg", 100 + i),
            10 + i as u64,
            180 * kb + (i * 37 * kb),
            30 + i as u64 * 9,
        );
    }
    put(root, "วิดีโอ/แนะนำบริษัท.mp4", 30, 12 * mb, 60);
    put(root, "วิดีโอ/อบรม/บทที่ 1.mp4", 31, 7 * mb, 45);
    put(root, "วิดีโอ/อบรม/บทที่ 2.mp4", 32, 6 * mb + 512 * kb, 44);
    put(root, "เพลง/เพลงประกอบ.mp3", 40, 4 * mb, 200);
    put(root, "เพลง/เสียงเตือน.wav", 41, 900 * kb, 300);

    // documents: same report saved twice, plus small ones
    put(root, "เอกสาร/รายงานประจำปี.pdf", 50, 2 * mb + 64 * kb, 10);
    put(
        root,
        "เอกสาร/สำรอง/รายงานประจำปี.pdf",
        50,
        2 * mb + 64 * kb,
        10,
    );
    put(root, "เอกสาร/ใบเสนอราคา_001.xlsx", 51, 85 * kb, 5);
    put(root, "เอกสาร/ใบเสนอราคา_002.xlsx", 52, 85 * kb, 4);
    put(root, "เอกสาร/สัญญา.docx", 53, 120 * kb, 120);
    put(root, "เอกสาร/ประชุม.txt", 54, 3 * kb, 2);
    put(root, "เอกสาร/readme.md", 55, 800, 1);
    put(root, "เอกสาร/ว่าง.txt", 56, 0, 1);

    // archives, programs, code
    put(root, "ดาวน์โหลด/ชุดติดตั้ง.zip", 60, 5 * mb, 15);
    put(root, "ดาวน์โหลด/ข้อมูลสำรอง.7z", 61, 8 * mb, 80);
    put(root, "ดาวน์โหลด/setup.exe", 62, 2 * mb, 33);
    put(root, "ดาวน์โหลด/driver.msi", 63, mb + 300 * kb, 33);
    put(root, "โปรแกรม/main.py", 70, 6 * kb, 7);
    put(root, "โปรแกรม/utils.py", 71, 2 * kb, 7);
    put(root, "โปรแกรม/config.json", 72, 700, 7);
    put(root, "โปรแกรม/index.html", 73, 14 * kb, 12);
    put(root, "โปรแกรม/style.css", 74, 9 * kb, 12);

    // tiny files in every small bucket
    for (i, len) in [1usize, 7, 40, 90, 300, 900].iter().enumerate() {
        put(
            root,
            &format!("เล็กๆ/ไฟล์เล็ก_{i}.dat"),
            80 + i as u64,
            *len,
            3,
        );
    }
    put(root, "เล็กๆ/ไม่มีนามสกุล", 90, 2 * kb, 3);
    assert!(independent_tally(root).0 >= 50);
}

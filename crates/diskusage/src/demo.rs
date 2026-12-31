//! A made-up home folder for documentation screenshots (RUSTWIN_DEMO=1), so
//! no real file names end up in the pictures.

use crate::scan::{Kind, Node};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Roughly `mean`, give or take half.
    fn around(&mut self, mean: u64) -> u64 {
        let spread = mean.max(2);
        mean / 2 + self.next() % spread
    }
}

const NOW: i64 = 1_798_675_200; // 31 Dec 2026

fn file(r: &mut Rng, name: &str, size: u64) -> Node {
    let size = size.div_ceil(4096).max(1) * 4096;
    Node::new(
        name,
        Kind::File,
        size,
        NOW - (r.next() % 400) as i64 * 86_400,
    )
}

fn dir(name: &str, kids: Vec<Node>) -> Node {
    let mut d = Node::new(name, Kind::Dir, 4096, 0);
    for k in kids {
        d.push(k);
    }
    d
}

fn many(r: &mut Rng, prefix: &str, ext: &str, n: usize, mean: u64) -> Vec<Node> {
    (1..=n)
        .map(|i| {
            let s = r.around(mean);
            file(r, &format!("{prefix} {i:03}.{ext}"), s)
        })
        .collect()
}

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

pub fn tree() -> Node {
    let r = &mut Rng(0x2545_f491_4f6c_dd1d);

    let movies = dir(
        "Movies",
        vec![
            file(r, "Lisbon trip.mov", 9 * GB / 2),
            file(r, "Birthday party.mp4", 2 * GB),
            file(r, "Screen recording.mov", 900 * MB),
            dir("Edits", many(r, "Clip", "mov", 24, 160 * MB)),
            dir("Exports", many(r, "Export", "mp4", 10, 250 * MB)),
        ],
    );

    let artists = [
        "Blue Harbour",
        "The Paper Kites",
        "Northbound",
        "Lumen",
        "Copper Fields",
        "Night Ferry",
        "Atlas Choir",
        "Wren",
    ];
    let music = dir(
        "Music",
        vec![dir(
            "Library",
            artists
                .iter()
                .map(|a| {
                    let albums = (1..=1 + r.next() % 3)
                        .map(|k| dir(&format!("Album {k}"), many(r, "Track", "m4a", 12, 8 * MB)))
                        .collect();
                    dir(a, albums)
                })
                .collect(),
        )],
    );

    let photos = dir(
        "Pictures",
        vec![
            dir(
                "Photos Library.photoslibrary",
                vec![dir(
                    "originals",
                    "0123456789ABCDEF"
                        .chars()
                        .map(|c| {
                            let mut v = many(r, "IMG", "heic", 60, 3 * MB);
                            v.extend(many(r, "IMG", "jpg", 20, 5 * MB));
                            v.extend(many(r, "VID", "mov", 3, 80 * MB));
                            dir(&c.to_string(), v)
                        })
                        .collect(),
                )],
            ),
            dir("Wallpapers", many(r, "Wallpaper", "png", 18, 6 * MB)),
        ],
    );

    // Lots of tiny files: the folder that wins on inodes, not on size.
    let node_modules = dir(
        "node_modules",
        (0..60)
            .map(|i| {
                let mut v = many(r, "index", "js", 25, 6_000);
                v.extend(many(r, "types", "ts", 8, 3_000));
                v.push(file(r, "package.json", 1_500));
                dir(&format!("package-{i:02}"), vec![dir("lib", v)])
            })
            .collect(),
    );
    let developer = dir(
        "Developer",
        vec![
            dir(
                "web-shop",
                vec![
                    node_modules,
                    dir("src", many(r, "component", "tsx", 40, 4_000)),
                    file(r, "package.json", 2_000),
                ],
            ),
            dir(
                "game-engine",
                vec![
                    dir(
                        "target",
                        vec![
                            dir("debug", many(r, "deps", "rlib", 90, 12 * MB)),
                            dir("release", many(r, "deps", "o", 120, 3 * MB)),
                        ],
                    ),
                    dir("src", many(r, "module", "rs", 30, 20_000)),
                ],
            ),
        ],
    );

    let documents = dir(
        "Documents",
        vec![
            dir("Invoices", many(r, "Invoice", "pdf", 36, 200_000)),
            dir("Taxes", many(r, "Return", "pdf", 6, 2 * MB)),
            file(r, "Thesis.docx", 14 * MB),
            file(r, "Budget.xlsx", 900_000),
            dir("Scans", many(r, "Scan", "pdf", 40, 4 * MB)),
        ],
    );

    let downloads = dir(
        "Downloads",
        vec![
            file(r, "Xcode.xip", 7 * GB),
            file(r, "Ubuntu.iso", 5 * GB / 2),
            file(r, "Design assets.zip", 1300 * MB),
            file(r, "Printer driver.pkg", 300 * MB),
            file(r, "App installer.dmg", 650 * MB),
        ],
    );

    let library = dir(
        "Library",
        vec![
            dir(
                "Caches",
                (0..20)
                    .map(|i| {
                        dir(
                            &format!("cache-{i:02}"),
                            many(r, "blob", "cache", 50, 40_000),
                        )
                    })
                    .collect(),
            ),
            dir(
                "Application Support",
                vec![
                    dir("Mail", many(r, "Message", "emlx", 300, 60_000)),
                    dir("Simulator", many(r, "Runtime", "dmg", 3, 2 * GB)),
                ],
            ),
        ],
    );

    let desktop = dir("Desktop", many(r, "Screenshot", "png", 14, 2 * MB));

    dir(
        "/Users/Alex",
        vec![
            movies, photos, developer, downloads, library, music, documents, desktop,
        ],
    )
}

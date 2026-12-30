//! Async texture cache for OS icons and image thumbnails.
//!
//! `get` returns immediately: a texture if it's ready, otherwise `None` while a
//! background worker loads it (most-recently-requested first, so whatever is on
//! screen now wins over things scrolled past). Callers draw a vector glyph in
//! the meantime.

use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// The OS icon for any path (apps, folders, documents).
    Icon,
    /// A downscaled preview of an image file.
    Thumbnail,
}

type Key = (PathBuf, u32, Source);

enum Slot {
    Pending,
    Ready(TextureHandle, u64),
    Failed,
}

pub struct TextureCache {
    ctx: egui::Context,
    slots: HashMap<Key, Slot>,
    queue: Arc<(Mutex<Vec<Key>>, Condvar)>,
    done: Receiver<(Key, Option<ColorImage>)>,
    frame: u64,
}

/// Don't decode images bigger than this for thumbnails.
const MAX_IMAGE_BYTES: u64 = 80 * 1024 * 1024;
const MAX_TEXTURES: usize = 800;

impl TextureCache {
    pub fn new(ctx: &egui::Context, workers: usize) -> Self {
        let queue: Arc<(Mutex<Vec<Key>>, Condvar)> = Default::default();
        let (tx, done) = mpsc::channel();
        for _ in 0..workers.max(1) {
            let (queue, tx, ctx): (_, Sender<_>, _) = (queue.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let key = {
                        let (lock, cv) = &*queue;
                        let mut q = lock.lock().unwrap();
                        while q.is_empty() {
                            q = cv.wait(q).unwrap();
                        }
                        q.pop().unwrap()
                    };
                    let img = load(&key.0, key.1, key.2);
                    if tx.send((key, img)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            ctx: ctx.clone(),
            slots: HashMap::new(),
            queue,
            done,
            frame: 0,
        }
    }

    /// Call once per frame before `get`: uploads finished loads, evicts old textures.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        for (key, img) in self.done.try_iter() {
            let slot = match img {
                Some(img) => {
                    let name = format!("{}@{}", key.0.display(), key.1);
                    Slot::Ready(
                        self.ctx.load_texture(name, img, TextureOptions::LINEAR),
                        self.frame,
                    )
                }
                None => Slot::Failed,
            };
            self.slots.insert(key, slot);
        }
        if self.slots.len() > MAX_TEXTURES {
            let mut ages: Vec<(u64, Key)> = self
                .slots
                .iter()
                .filter_map(|(k, s)| {
                    if let Slot::Ready(_, used) = s {
                        Some((*used, k.clone()))
                    } else {
                        None
                    }
                })
                .collect();
            ages.sort_by_key(|(used, _)| *used);
            for (_, k) in ages.into_iter().take(MAX_TEXTURES / 4) {
                self.slots.remove(&k);
            }
        }
    }

    /// The texture for `path`, or `None` while it loads (or if there is none).
    pub fn get(&mut self, path: &Path, size: u32, source: Source) -> Option<TextureHandle> {
        let key = (path.to_path_buf(), size, source);
        match self.slots.get_mut(&key) {
            Some(Slot::Ready(tex, used)) => {
                *used = self.frame;
                Some(tex.clone())
            }
            Some(Slot::Pending | Slot::Failed) => None,
            None => {
                let (lock, cv) = &*self.queue;
                lock.lock().unwrap().push(key.clone());
                cv.notify_one();
                self.slots.insert(key, Slot::Pending);
                None
            }
        }
    }

    /// Forget everything about `path` (e.g. after it changed on disk).
    pub fn invalidate(&mut self, path: &Path) {
        self.slots.retain(|k, _| k.0 != path);
    }

    /// Drop queued loads nobody is waiting for any more (e.g. after navigating away).
    pub fn clear_queue(&mut self) {
        let (lock, _) = &*self.queue;
        let dropped: Vec<Key> = std::mem::take(&mut *lock.lock().unwrap());
        for k in dropped {
            self.slots.remove(&k);
        }
    }
}

fn load(path: &Path, size: u32, source: Source) -> Option<ColorImage> {
    match source {
        Source::Icon => {
            let px = crate::sysicon::icon(path, size)?;
            Some(ColorImage::from_rgba_unmultiplied(
                [px.width as usize, px.height as usize],
                &px.rgba,
            ))
        }
        Source::Thumbnail => {
            if std::fs::metadata(path).ok()?.len() > MAX_IMAGE_BYTES {
                return None;
            }
            let img = image::ImageReader::open(path)
                .ok()?
                .with_guessed_format()
                .ok()?
                .decode()
                .ok()?;
            let thumb = img.thumbnail(size, size).to_rgba8();
            Some(ColorImage::from_rgba_unmultiplied(
                [thumb.width() as usize, thumb.height() as usize],
                thumb.as_raw(),
            ))
        }
    }
}

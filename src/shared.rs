pub mod shell;
pub mod transfer;
pub mod winfs;

use anyhow::{Result, ensure};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn system() -> Self {
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x03ff == 0x19 {
            Self::Ru
        } else {
            Self::En
        }
    }

    pub fn t<'a>(self, ru: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Ru => ru,
            Lang::En => en,
        }
    }
}

#[derive(Clone)]
pub struct Job {
    pub lang: Lang,
    state: Arc<Status>,
}

#[derive(Default)]
struct Status {
    cancelled: AtomicBool,
    progress: AtomicU32,
}

impl Job {
    pub fn new(lang: Lang) -> Self {
        Self {
            lang,
            state: Arc::default(),
        }
    }
    pub fn cancel(&self) {
        self.state.cancelled.store(true, Ordering::Relaxed);
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            !self.state.cancelled.load(Ordering::Relaxed),
            "{}",
            self.lang.t("Операция отменена", "Cancelled")
        );
        Ok(())
    }
    pub fn advance(&self, done: u64, total: u64) -> Result<()> {
        self.state.progress.store(
            ((done as f64 / total.max(1) as f64) * 100.0).min(99.0) as u32,
            Ordering::Relaxed,
        );
        self.check()
    }
    pub fn percent(&self) -> u32 {
        self.state.progress.load(Ordering::Relaxed)
    }
}

pub fn bytes(n: u64, l: Lang) -> String {
    let labels = if l == Lang::Ru {
        ["Б", "КиБ", "МиБ", "ГиБ", "ТиБ"]
    } else {
        ["B", "KiB", "MiB", "GiB", "TiB"]
    };
    let mut value = n as f64;
    let mut index = 0;
    while value >= 1024.0 && index < labels.len() - 1 {
        index += 1;
        value /= 1024.0;
    }
    let num = if index == 0 || value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    format!(
        "{} {}",
        if l == Lang::Ru {
            num.replace('.', ",")
        } else {
            num
        },
        labels[index]
    )
}

pub fn short_error(e: &anyhow::Error) -> String {
    let msg = format!("{e:#}");
    if msg.chars().count() > 250 {
        format!(
            "{}…{}",
            msg.chars().take(105).collect::<String>(),
            msg.chars()
                .rev()
                .take(120)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>()
        )
    } else {
        msg
    }
}

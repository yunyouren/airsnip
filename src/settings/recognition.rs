// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14/15 and SYS-10. Shared settings, including legacy local tools preferences.
use super::Config;
use crate::i18n::studio::L;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Text,
    Translate,
    Formula,
    Table,
    Code,
    Image,
    Combine,
    Compare,
    Visual,
}
impl Tool {
    pub const ALL: [Self; 9] = [
        Self::Text,
        Self::Translate,
        Self::Formula,
        Self::Table,
        Self::Code,
        Self::Image,
        Self::Combine,
        Self::Compare,
        Self::Visual,
    ];
    pub(crate) fn label(self) -> L {
        match self {
            Self::Text => L::Ocr,
            Self::Translate => L::ShotTranslate,
            Self::Formula => L::Formula,
            Self::Table => L::Table,
            Self::Code => L::Code,
            Self::Image => L::Picture,
            Self::Combine => L::Montage,
            Self::Compare => L::Compare,
            Self::Visual => L::Visual,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Recognition {
    pub popup: bool,
    pub copy: bool,
    pub smart: bool,
    pub dismiss: bool,
    pub windows_only: bool,
    pub idle: u64,
    pub direction: usize,
    pub history: bool,
    pub days: usize,
    pub limit: usize,
    pub order: Vec<Tool>,
    pub hidden: Vec<Tool>,
}
impl Default for Recognition {
    fn default() -> Self {
        Self {
            popup: true,
            copy: true,
            smart: true,
            dismiss: true,
            windows_only: false,
            idle: 60,
            direction: 0,
            history: false,
            days: 30,
            limit: 30,
            order: Tool::ALL.to_vec(),
            hidden: vec![],
        }
    }
}
impl Recognition {
    pub fn load() -> Self {
        Config::load().recognition
    }
    pub(super) fn normalize(&mut self, legacy: bool) {
        if legacy {
            let dir = Config::config_dir();
            self.popup = !dir.join("popup.off").exists();
            self.history = dir.join("history.on").exists();
            if let Ok(bytes) = std::fs::read(dir.join("tools.json"))
                && let Ok(old) = serde_json::from_slice::<serde_json::Value>(&bytes)
            {
                self.days = old["days"].as_u64().unwrap_or(30) as usize;
                self.limit = old["limit"].as_u64().unwrap_or(30) as usize;
                for (field, target) in [("order", &mut self.order), ("hidden", &mut self.hidden)] {
                    if let Some(items) = old[field].as_array() {
                        *target = items
                            .iter()
                            .filter_map(|item| match item.as_str()? {
                                "提取文字" => Some(Tool::Text), // i18n:keep legacy tools.json key, never displayed
                                "英译中" | "中译英" => Some(Tool::Translate), // i18n:keep legacy tools.json key, never displayed
                                "公式 → LaTeX" => Some(Tool::Formula), // i18n:keep legacy tools.json key, never displayed
                                "表格识别" => Some(Tool::Table), // i18n:keep legacy tools.json key, never displayed
                                "二维码" => Some(Tool::Code),    // i18n:keep legacy tools.json key, never displayed
                                _ => None,
                            })
                            .collect();
                    }
                }
            }
        }
        self.limit = self.limit.clamp(1, 500);
        self.days = self.days.min(3650);
        self.idle = self.idle.min(600);
        self.direction = self.direction.min(2);
        if !self.popup && !self.copy {
            self.popup = true;
        }
        let mut order = Vec::new();
        for &item in self.order.iter().chain(Tool::ALL.iter()) {
            if !order.contains(&item) {
                order.push(item)
            }
        }
        self.order = order;
        self.hidden.sort_by_key(|v| *v as usize);
        self.hidden.dedup();
        if self.hidden.len() == Tool::ALL.len() {
            self.hidden.clear();
        }
    }
    pub fn visible(&self) -> impl Iterator<Item = Tool> + '_ {
        self.order.iter().copied().filter(|t| !self.hidden.contains(t))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_defaults_and_repair() {
        let mut r = Recognition::default();
        assert!(r.popup && r.copy && r.smart && !r.history && r.idle == 60);
        r.order = vec![Tool::Code, Tool::Code];
        r.copy = false;
        r.popup = false;
        r.normalize(false);
        assert_eq!(r.order.len(), Tool::ALL.len());
        assert_eq!(r.order.last(), Some(&Tool::Visual));
        assert!(r.popup);
        assert_eq!(r.order[0], Tool::Code);
    }
}

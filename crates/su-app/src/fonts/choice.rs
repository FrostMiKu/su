use mirui::core::persistence::{
    PersistenceError,
    archive::{Schema, Value, Writer},
    value::PersistValue,
};

use super::catalog::{SystemFontFamily, find_system_font};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRole {
    Ui,
    Heading,
    Body,
}

impl FontRole {
    pub const ALL: [Self; 3] = [Self::Ui, Self::Heading, Self::Body];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ui => "界面字体",
            Self::Heading => "标题字体",
            Self::Body => "正文字体",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Ui => "侧边栏、导航和按钮",
            Self::Heading => "日记日期、页面标题和段落标题",
            Self::Body => "笔记的阅读和编辑",
        }
    }
}

/// Each role has exactly one selection. System families come from the process-wide catalog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontChoice {
    #[default]
    Sans,
    Serif,
    Mono,
    System(&'static SystemFontFamily),
}

impl FontChoice {
    pub const PRESETS: [Self; 3] = [Self::Sans, Self::Serif, Self::Mono];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sans => "无衬线体",
            Self::Serif => "衬线体",
            Self::Mono => "等宽字体",
            Self::System(family) => &family.display_name,
        }
    }

    pub fn badge(self) -> Option<&'static str> {
        match self {
            Self::System(family) => family.has_cjk.then_some("中文"),
            _ => Some("预设"),
        }
    }

    // Keep preset keys separate from the canonical names of installed families.
    fn key(self) -> &'static str {
        match self {
            Self::Sans => "\0sans",
            Self::Serif => "\0serif",
            Self::Mono => "\0mono",
            Self::System(family) => &family.name,
        }
    }

    fn from_key(key: &str) -> Self {
        Self::PRESETS
            .into_iter()
            .find(|choice| choice.key() == key)
            .or_else(|| find_system_font(key).map(Self::System))
            .unwrap_or_default()
    }
}

impl PersistValue for FontChoice {
    const SCHEMA: Schema = String::SCHEMA;
    type Prepared = Self;

    fn encode(&self, writer: &mut Writer<'_>) -> Result<(), PersistenceError> {
        writer.bytes(self.key().as_bytes())
    }

    fn prepare(&self, value: Value<'_>) -> Result<Self, PersistenceError> {
        Ok(Self::from_key(&String::new().prepare(value)?))
    }

    fn apply(&mut self, prepared: Self) {
        *self = prepared;
    }
}

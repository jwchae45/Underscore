//! Non-secret preferences; secrets live in the credential store.

use crate::error::CoreError;
use crate::facade::Core;
use crate::marks::ColorId;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::BTreeMap;

pub const DEFAULT_OPENALEX_BASE_URL: &str = "https://api.openalex.org";
pub const DEFAULT_NOTE_FONT_PT: f64 = 9.0;
const NOT_ON_BATTERY: &str = "not_on_battery";

/// The five highlight colors, H1 to H5, as `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    #[serde(rename = "H1")]
    pub h1: String,
    #[serde(rename = "H2")]
    pub h2: String,
    #[serde(rename = "H3")]
    pub h3: String,
    #[serde(rename = "H4")]
    pub h4: String,
    #[serde(rename = "H5")]
    pub h5: String,
}

impl Default for Palette {
    fn default() -> Self {
        Palette {
            h1: "#FDE68A".to_owned(),
            h2: "#A7F3D0".to_owned(),
            h3: "#BFDBFE".to_owned(),
            h4: "#FBCFE8".to_owned(),
            h5: "#DDD6FE".to_owned(),
        }
    }
}

impl Palette {
    pub fn color(&self, id: ColorId) -> &str {
        match id {
            ColorId::H1 => &self.h1,
            ColorId::H2 => &self.h2,
            ColorId::H3 => &self.h3,
            ColorId::H4 => &self.h4,
            ColorId::H5 => &self.h5,
        }
    }

    fn set(&mut self, id: ColorId, hex: String) {
        match id {
            ColorId::H1 => self.h1 = hex,
            ColorId::H2 => self.h2 = hex,
            ColorId::H3 => self.h3 = hex,
            ColorId::H4 => self.h4 = hex,
            ColorId::H5 => self.h5 = hex,
        }
    }

    fn with_overrides(overrides: &BTreeMap<ColorId, String>) -> Palette {
        let mut palette = Palette::default();
        for (id, hex) in overrides {
            if is_palette_hex(hex) {
                palette.set(*id, hex.trim().to_owned());
            }
        }
        palette
    }
}

pub fn is_palette_hex(value: &str) -> bool {
    let v = value.trim();
    v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub palette: Palette,
    /// The client's own vocabularies, stored opaquely: sidebar widget order,
    /// appearance, paper rendering mode.
    pub widget_order: Option<String>,
    pub appearance: Option<String>,
    pub paper_rendering: Option<String>,
    /// The id of the installed font notes are exported in.
    pub export_font: Option<String>,
    /// The size of note text on the page, in points.
    pub note_font_pt: f64,
    /// Whether papers are read in the background also without a power supply.
    pub background_on_battery: bool,
    pub openalex_base_url: String,
}

/// A partial update. A field left `None` is untouched; an empty string clears a text
/// preference back to its default.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct SettingsPatch {
    pub palette: Option<BTreeMap<ColorId, String>>,
    pub widget_order: Option<String>,
    pub appearance: Option<String>,
    pub paper_rendering: Option<String>,
    pub export_font: Option<String>,
    pub note_font_pt: Option<f64>,
    pub background_on_battery: Option<bool>,
    pub openalex_base_url: Option<String>,
}

fn present(value: Option<&String>) -> Option<String> {
    value
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// A service origin the app will send requests to: http or https, a host, no userinfo, no
/// query, no fragment.
pub fn validate_base_url(value: &str, what: &str) -> Result<String, CoreError> {
    let trimmed = value.trim();
    let url = url::Url::parse(trimmed)
        .map_err(|e| CoreError::InvalidInput(format!("{what} is not a URL: {e}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::InvalidInput(format!(
            "{what} must start with http:// or https://"
        )));
    }
    if url.host_str().is_none() {
        return Err(CoreError::InvalidInput(format!("{what} has no host")));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::InvalidInput(format!(
            "{what} must not carry a username or password"
        )));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(CoreError::InvalidInput(format!(
            "{what} must not carry a query or fragment"
        )));
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

fn is_note_font_pt(value: f64) -> bool {
    (6.0..=18.0).contains(&value)
}

pub(crate) fn settings_from(rows: &BTreeMap<String, String>) -> Settings {
    let overrides: BTreeMap<ColorId, String> = rows
        .get("palette")
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();
    Settings {
        palette: Palette::with_overrides(&overrides),
        widget_order: present(rows.get("widget_order")),
        appearance: present(rows.get("appearance")),
        paper_rendering: present(rows.get("paper_rendering")),
        export_font: present(rows.get("export_font")),
        note_font_pt: rows
            .get("note_font_pt")
            .and_then(|v| v.parse().ok())
            .filter(|v| is_note_font_pt(*v))
            .unwrap_or(DEFAULT_NOTE_FONT_PT),
        background_on_battery: !rows.contains_key(NOT_ON_BATTERY),
        openalex_base_url: present(rows.get("openalex_base_url"))
            .unwrap_or_else(|| DEFAULT_OPENALEX_BASE_URL.to_owned()),
    }
}

pub(crate) async fn read_rows(
    pool: &sqlx::SqlitePool,
) -> Result<BTreeMap<String, String>, CoreError> {
    let rows = sqlx::query("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;
    let mut map = BTreeMap::new();
    for row in rows {
        map.insert(
            row.try_get::<String, _>("key")?,
            row.try_get::<String, _>("value")?,
        );
    }
    Ok(map)
}

pub struct SettingsHandle<'a> {
    core: &'a Core,
}

impl Core {
    pub fn settings(&self) -> SettingsHandle<'_> {
        SettingsHandle { core: self }
    }
}

impl SettingsHandle<'_> {
    pub async fn get(&self) -> Result<Settings, CoreError> {
        let library = self.core.library()?;
        Ok(settings_from(&read_rows(library.store.pool()).await?))
    }

    pub async fn palette(&self) -> Result<Palette, CoreError> {
        Ok(self.get().await?.palette)
    }

    pub async fn update(&self, patch: SettingsPatch) -> Result<Settings, CoreError> {
        let library = self.core.library()?;
        let mut writes: Vec<(&str, Option<String>)> = Vec::new();
        if let Some(palette) = &patch.palette {
            for (id, hex) in palette {
                if !is_palette_hex(hex) {
                    return Err(CoreError::InvalidInput(format!(
                        "{} must be a #RRGGBB color, not {hex:?}",
                        id.as_str()
                    )));
                }
            }
            let kept: BTreeMap<ColorId, String> = palette
                .iter()
                .filter(|(id, hex)| Palette::default().color(**id) != hex.trim())
                .map(|(id, hex)| (*id, hex.trim().to_owned()))
                .collect();
            writes.push((
                "palette",
                (!kept.is_empty()).then(|| serde_json::to_string(&kept).unwrap_or_default()),
            ));
        }
        for (key, value) in [
            ("widget_order", &patch.widget_order),
            ("appearance", &patch.appearance),
            ("paper_rendering", &patch.paper_rendering),
            ("export_font", &patch.export_font),
        ] {
            if let Some(v) = value {
                writes.push((key, present(Some(v))));
            }
        }
        if let Some(size) = patch.note_font_pt {
            if !is_note_font_pt(size) {
                return Err(CoreError::InvalidInput(format!(
                    "The size of note text must be between 6 and 18 points, not {size}."
                )));
            }
            writes.push((
                "note_font_pt",
                (size != DEFAULT_NOTE_FONT_PT).then(|| size.to_string()),
            ));
        }
        if let Some(is_wanted) = patch.background_on_battery {
            writes.push((NOT_ON_BATTERY, (!is_wanted).then(|| "1".to_owned())));
        }
        if let Some(url) = &patch.openalex_base_url {
            writes.push((
                "openalex_base_url",
                present(Some(url))
                    .map(|u| validate_base_url(&u, "the OpenAlex base URL"))
                    .transpose()?,
            ));
        }
        let mut tx = library.store.begin().await?;
        for (key, value) in writes {
            match value {
                Some(value) => {
                    sqlx::query(
                        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    )
                    .bind(key)
                    .bind(value)
                    .execute(&mut *tx)
                    .await?;
                }
                None => {
                    sqlx::query("DELETE FROM settings WHERE key = ?")
                        .bind(key)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
        self.core.background_queue().wake();
        self.get().await
    }
}

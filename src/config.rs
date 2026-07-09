use serde::{Deserialize, Serialize};
use anyhow::Result;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    pub resolution: Resolution,
    pub framerate: u32,
    pub bitrate_mbps: u32,
    pub default_clip_seconds: u32,
    pub buffer_length_seconds: u32,
    pub game_whitelist: Vec<String>,
    pub output_dir: PathBuf,
    /// Path to ffmpeg.exe. Defaults to "ffmpeg" (must be on PATH).
    pub ffmpeg_path: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    P720,
    P1080,
    P1440,
    P2160,
    Native,
}

impl Resolution {
    pub fn as_ffmpeg_scale(&self) -> Option<&'static str> {
        match self {
            Resolution::P720 => Some("1280:720"),
            Resolution::P1080 => Some("1920:1080"),
            Resolution::P1440 => Some("2560:1440"),
            Resolution::P2160 => Some("3840:2160"),
            Resolution::Native => None,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            resolution: Resolution::Native,
            framerate: 60,
            bitrate_mbps: 25,
            default_clip_seconds: 30,
            buffer_length_seconds: 300,
            game_whitelist: vec![
                "cs2.exe".into(),
                "valorant.exe".into(),
                "RainbowSix.exe".into(),
                "League of Legends.exe".into(),
            ],
            output_dir: dirs::video_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("february"),
            ffmpeg_path: "ffmpeg".to_string(),
        }
    }
}

impl Config {
    fn path() -> Result<PathBuf> {
        let dir = dirs::config_dir()
            .ok_or_else(|| anyhow::anyhow!("no config dir available on this platform"))?
            .join("february");
        std::fs::create_dir_all(&dir)?;
        Ok(dir.join("config.toml"))
    }

    pub fn load_or_default() -> Result<Self> {
        let path = Self::path()?;
        if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            Ok(toml::from_str(&text)?)
        } else {
            let cfg = Self::default();
            std::fs::create_dir_all(&cfg.output_dir)?;
            cfg.save()?;
            Ok(cfg)
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

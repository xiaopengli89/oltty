//! Read typography, background and keyboard settings; never modify Ghostty files.
use std::{
    collections::{HashSet, VecDeque},
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct GhosttyConfig {
    pub family: String,
    /// Ghostty points: logical pixels on macOS, converted at 96 DPI elsewhere.
    pub size: f32,
    /// Window RGB background; None retains the original window color.
    pub background_color: Option<u32>,
    pub background: BackgroundImage,
    pub macos_option_as_alt: MacosOptionAsAlt,
    pub command: Option<String>,
    family_set: bool,
}

/// Matches GhosttyOptionAsAlt in the libghostty-vt 1.0.2 key encoder ABI.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MacosOptionAsAlt {
    #[default]
    False = 0,
    True = 1,
    Left = 2,
    Right = 3,
}

impl MacosOptionAsAlt {
    pub fn applies(self, right: bool) -> bool {
        match self {
            Self::False => false,
            Self::True => true,
            Self::Left => !right,
            Self::Right => right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackgroundFit {
    #[default]
    Contain,
    Cover,
    Stretch,
    None,
}

#[derive(Debug, Clone)]
pub struct BackgroundImage {
    pub path: Option<PathBuf>,
    pub opacity: f32,
    pub fit: BackgroundFit,
}

impl Default for BackgroundImage {
    fn default() -> Self {
        Self {
            path: None,
            opacity: 1.,
            fit: BackgroundFit::Contain,
        }
    }
}

fn resolve_path(value: &str, base: &Path, home: Option<&Path>) -> PathBuf {
    let path = if let Some(relative) = value.strip_prefix("~/") {
        home.map(|home| home.join(relative))
            .unwrap_or_else(|| PathBuf::from(value))
    } else {
        PathBuf::from(value)
    };
    if path.is_absolute() {
        path
    } else {
        base.join(path)
    }
}

impl Default for GhosttyConfig {
    fn default() -> Self {
        Self {
            family: default_family().into(),
            size: 12.,
            background_color: None,
            background: BackgroundImage::default(),
            macos_option_as_alt: MacosOptionAsAlt::default(),
            command: None,
            family_set: false,
        }
    }
}

fn default_family() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(windows) {
        "Consolas"
    } else {
        "monospace"
    }
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(value)
}

impl GhosttyConfig {
    pub fn load() -> Self {
        let home = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let xdg = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home.as_ref().map(|p| p.join(".config")));
        let mut directories = Vec::new();
        if let Some(xdg) = xdg {
            directories.push(xdg.join("ghostty"));
        }
        #[cfg(target_os = "windows")]
        if let Some(app_data) = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            directories.push(app_data.join("ghostty"));
        }
        if cfg!(target_os = "macos") {
            if let Some(home) = &home {
                directories.push(home.join("Library/Application Support/com.mitchellh.ghostty"));
            }
        }
        let mut queue: VecDeque<_> = directories
            .into_iter()
            .flat_map(|p| [(p.join("config"), true), (p.join("config.ghostty"), true)])
            .collect();
        let mut visited = HashSet::new();
        let mut config = Self::default();
        while let Some((path, optional)) = queue.pop_front() {
            let canonical = match fs::canonicalize(&path) {
                Ok(path) => path,
                Err(error) => {
                    if !optional || error.kind() != std::io::ErrorKind::NotFound {
                        eprintln!("Cannot read Ghostty config {}: {error}", path.display());
                    }
                    continue;
                }
            };
            if !visited.insert(canonical.clone()) {
                continue;
            }
            if visited.len() > 64 {
                eprintln!("Ghostty config include limit exceeded");
                break;
            }
            let text = match fs::metadata(&canonical).and_then(|m| {
                if !m.is_file() || m.len() > 1024 * 1024 {
                    return Err(std::io::Error::other("expected a config file under 1 MiB"));
                }
                fs::read_to_string(&canonical)
            }) {
                Ok(text) => text,
                Err(error) => {
                    eprintln!("Cannot read Ghostty config {}: {error}", path.display());
                    continue;
                }
            };
            // Ghostty loads includes after default files, in declaration order.
            let base = path.parent().unwrap_or(Path::new("."));
            for (include, optional) in config.parse_at(&text, base, home.as_deref()) {
                let include = resolve_path(&include, base, home.as_deref());
                queue.push_back((include, optional));
            }
        }
        config
    }

    fn parse_at(&mut self, text: &str, base: &Path, home: Option<&Path>) -> Vec<(String, bool)> {
        let mut includes = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "font-family" => {
                    let value = unquote(value);
                    if value.is_empty() {
                        self.family = default_family().into();
                        self.family_set = false;
                    } else if !self.family_set {
                        // Repeated entries are fallback families. GPUI selects
                        // fallback glyphs itself; use the first primary family.
                        self.family = value.into();
                        self.family_set = true;
                    }
                }
                "font-size" => {
                    if value.is_empty() {
                        self.size = 12.;
                    } else if let Ok(size) = unquote(value).parse::<f32>() {
                        if size.is_finite() && (5.0..=72.0).contains(&size) {
                            self.size = size;
                        }
                    }
                }
                "macos-option-as-alt" => {
                    self.macos_option_as_alt = match unquote(value) {
                        "" | "false" => MacosOptionAsAlt::False,
                        "true" => MacosOptionAsAlt::True,
                        "left" => MacosOptionAsAlt::Left,
                        "right" => MacosOptionAsAlt::Right,
                        _ => {
                            eprintln!("Invalid macos-option-as-alt: {value}");
                            self.macos_option_as_alt
                        }
                    };
                }
                "command" => {
                    let value = unquote(value).trim();
                    self.command = (!value.is_empty()).then(|| value.into());
                }
                "background" => {
                    let value = unquote(value);
                    if value.is_empty() {
                        self.background_color = None;
                    } else if let Some(color) = parse_color(value) {
                        self.background_color = Some(color);
                    } else {
                        eprintln!("Invalid background: {value}");
                    }
                }
                "background-image" => {
                    let value = unquote(value);
                    self.background.path = if value.is_empty() {
                        None
                    } else {
                        Some(resolve_path(value, base, home))
                    };
                }
                "background-image-opacity" => {
                    if value.is_empty() {
                        self.background.opacity = 1.;
                    } else if let Ok(opacity) = unquote(value).parse::<f32>() {
                        if opacity.is_finite() && opacity >= 0. {
                            self.background.opacity = opacity.min(1.);
                        }
                    }
                }
                "background-image-fit" => {
                    self.background.fit = match unquote(value) {
                        "" | "contain" => BackgroundFit::Contain,
                        "cover" => BackgroundFit::Cover,
                        "stretch" => BackgroundFit::Stretch,
                        "none" => BackgroundFit::None,
                        _ => self.background.fit,
                    };
                }
                "config-file" => {
                    if value.is_empty() {
                        includes.clear();
                    } else {
                        let (value, optional) = value
                            .strip_prefix('?')
                            .map(|p| (p, true))
                            .unwrap_or((value, false));
                        includes.push((unquote(value).into(), optional));
                    }
                }
                _ => {}
            }
        }
        includes
    }

    pub fn logical_size(&self) -> f32 {
        if cfg!(target_os = "macos") {
            self.size
        } else {
            self.size * 96. / 72.
        }
    }
}

fn parse_color(value: &str) -> Option<u32> {
    #[repr(C)]
    #[derive(Default)]
    struct Rgb {
        r: u8,
        g: u8,
        b: u8,
    }
    unsafe extern "C" {
        fn ghostty_color_parse(value: *const std::ffi::c_char, len: usize, out: *mut Rgb) -> i32;
    }
    let mut color = Rgb::default();
    // SAFETY: input is valid for len bytes; Rgb matches GhosttyColorRgb in
    // libghostty-vt 1.0.2. Reuse its hex syntax and embedded X11 name table.
    let result = unsafe { ghostty_color_parse(value.as_ptr().cast(), value.len(), &mut color) };
    (result == 0)
        .then(|| (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b))
}

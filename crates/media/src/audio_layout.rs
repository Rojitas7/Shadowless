//! Recording-time audio routing embedded as one container tag.
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::{
    input_options, replace_export, CancellationToken, Format, MediaError, MediaService, ToolPaths,
};

pub(crate) const TAG: &str = "shadowless_audio_layout";
pub(crate) const ANONYMOUS_MIX: &str = "unknown mixed sources";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AudioLayout {
    pub version: u8,
    pub groups: Vec<LayoutGroup>,
    pub streams: Vec<LayoutStream>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LayoutGroup {
    pub id: String,
    pub name: String,
    pub individual: bool,
}

impl LayoutGroup {
    /// A fixed Groups recording bus. Its ID marks the role independently of any observed app identities.
    pub fn recording_category(title: &str) -> Option<Self> {
        Some(Self { id: Self::category_id(title)?.into(), name: title.into(), individual: false })
    }

    fn category_id(title: &str) -> Option<&'static str> {
        match title {
            "PC" => Some("pc"),
            "Game" => Some("game"),
            "Chat" => Some("chat"),
            "Music" => Some("music"),
            "Microphone" => Some("mic"),
            _ => None,
        }
    }

    fn is_recording_category(&self) -> bool {
        !self.individual && Self::category_id(&self.name) == Some(self.id.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LayoutStream {
    /// Ordinal among audio streams, independent of FFmpeg's absolute stream index.
    pub audio_index: u32,
    pub group_id: String,
    pub sources: Vec<String>,
}

impl AudioLayout {
    /// Version 2 can describe fixed recording categories without identified sources.
    pub const RECORDING_CATEGORIES_VERSION: u8 = 2;

    pub fn to_tag(&self) -> String {
        let groups = self.groups.iter().map(|group| {
            format!(
                "G:{},{},{}",
                escape(&group.id),
                escape(&group.name),
                if group.individual { 'i' } else { 'c' }
            )
        });
        let streams = self.streams.iter().map(|stream| {
            let sources = stream
                .sources
                .iter()
                .map(|source| escape(source))
                .collect::<Vec<_>>()
                .join("+");
            format!(
                "S:{},{},{}",
                stream.audio_index,
                escape(&stream.group_id),
                sources
            )
        });
        let records = groups.chain(streams).collect::<Vec<_>>().join(";");
        format!("v{};{records};E:{}", self.version, records.len())
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        // A complete-looking final source in an older tag could be the prefix
        // of a shared stream. Require the writer's end record and byte count.
        let (version, payload) = tag.split_once(';')?;
        let version = match version {
            "v1" => 1,
            "v2" => Self::RECORDING_CATEGORIES_VERSION,
            _ => return None,
        };
        let (records, length) = payload.rsplit_once(";E:")?;
        if length.parse::<usize>().ok()? != records.len() {
            return None;
        }
        let mut layout = Self {
            version,
            groups: Vec::new(),
            streams: Vec::new(),
        };
        if !records.is_empty() {
            for record in records.split(';') {
                if !layout.read_record(record) {
                    return None;
                }
            }
        }
        let mut sources = HashSet::new();
        if layout
            .streams
            .iter()
            .flat_map(|stream| &stream.sources)
            .any(|source| !sources.insert(source.to_ascii_lowercase()))
            || layout.groups.iter().any(|group| {
                let mut streams = layout
                    .streams
                    .iter()
                    .filter(|stream| stream.group_id == group.id);
                match streams.next() {
                    None => true,
                    Some(first) if group.individual => {
                        first.sources.len() != 1 || streams.any(|stream| stream.sources.len() != 1)
                    }
                    Some(_) => streams.next().is_some(),
                }
            })
            || layout.to_tag() != tag
        {
            return None;
        }
        Some(layout)
    }

    fn read_record(&mut self, record: &str) -> bool {
        let Some((kind, fields)) = record.split_once(':') else {
            return false;
        };
        let [a, b, c] = fields.split(',').collect::<Vec<_>>()[..] else {
            return false;
        };
        match kind {
            "G" => {
                let (Some(id), Some(name)) = (unescape(a), unescape(b)) else {
                    return false;
                };
                if id.is_empty()
                    || !id.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte)
                    })
                    || name.trim().is_empty()
                    || name.chars().any(char::is_control)
                    || !matches!(c, "i" | "c")
                    || self.groups.iter().any(|group| group.id == id)
                {
                    return false;
                }
                let group = LayoutGroup {
                    id,
                    name,
                    individual: c == "i",
                };
                if self.version == Self::RECORDING_CATEGORIES_VERSION && !group.is_recording_category() {
                    return false;
                }
                self.groups.push(group);
            }
            "S" => {
                let (Ok(audio_index), Some(group_id)) = (a.parse(), unescape(b)) else {
                    return false;
                };
                let Some(group) = self.groups.iter().find(|group| group.id == group_id) else {
                    return false;
                };
                let sources = if c.is_empty() && self.version == Self::RECORDING_CATEGORIES_VERSION
                    && group.is_recording_category()
                {
                    Vec::new()
                } else {
                    let Some(sources) = c.split('+').map(unescape).collect::<Option<Vec<_>>>() else {
                        return false;
                    };
                    sources
                };
                if audio_index as usize != self.streams.len()
                    || !sources.iter().all(|source| source_title(source).is_some())
                {
                    return false;
                }
                self.streams.push(LayoutStream {
                    audio_index,
                    group_id,
                    sources,
                });
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn group(&self, stream: &LayoutStream) -> &LayoutGroup {
        self.groups
            .iter()
            .find(|group| group.id == stream.group_id)
            .expect("validated layout group")
    }

    pub(crate) fn title<'a>(&'a self, stream: &'a LayoutStream) -> &'a str {
        let group = self.group(stream);
        if group.individual && stream.sources.len() == 1 {
            return source_title(&stream.sources[0]).expect("validated layout source");
        }
        &group.name
    }
}

impl crate::StreamInfo {
    /// Physical stream title, independent of an embedded Shadowless layout.
    pub fn recorded_title(&self) -> Option<&str> {
        [
            self.tags.title.as_deref(),
            self.tags.name.as_deref(),
            self.tags.handler_name.as_deref().filter(|name| {
                !name.eq_ignore_ascii_case("SoundHandler") && !name.eq_ignore_ascii_case("AudioHandler")
            }),
        ].into_iter().flatten().find(|title| !title.trim().is_empty())
    }
}

fn source_title(source: &str) -> Option<&str> {
    match source {
        "mic" => Some("Microphone"),
        "system" => Some("PC"),
        ANONYMOUS_MIX => Some("Unknown mixed sources"),
        key if key.starts_with("off:") => key.strip_prefix("off:").filter(|title| {
            title.strip_prefix("App (off): ").or_else(|| title.strip_prefix("Game (off): "))
                .is_some_and(|name| !name.trim().is_empty() && !name.chars().any(char::is_control))
        }),
        key => key
            .strip_prefix("app:")
            .filter(|name| !name.trim().is_empty() && !name.chars().any(char::is_control)),
    }
}

// Same safe alphabet as contracts::group_wire. Media has no capture-contract dependency.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"._-:@".contains(&byte) {
            out.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out)
        .ok()
        .filter(|text| !text.contains('\0'))
}

pub(crate) fn map_layout(command: &mut Command, format: Format, layout: Option<&AudioLayout>) {
    command.args([
        "-metadata",
        &format!(
            "{TAG}={}",
            layout.map_or_else(String::new, AudioLayout::to_tag)
        ),
    ]);
    if let Some(layout) = layout {
        if format.input == "mov" {
            command.args(["-movflags", "+use_metadata_tags"]);
        }
        for stream in &layout.streams {
            let selector = format!("-metadata:s:a:{}", stream.audio_index);
            let title = layout.title(stream);
            command.args([
                &selector,
                &format!("title={title}"),
                &selector,
                &format!("handler_name={title}"),
            ]);
        }
    }
}

/// Embed the routing of a finalized recording with the default media tools.
pub fn write_audio_layout(path: &Path, layout: &AudioLayout) -> Result<(), MediaError> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or(MediaError::InvalidSource("Invalid recording name"))?;
    MediaService::new(parent, ToolPaths::default())?.write_audio_layout(
        Path::new(name),
        layout,
        &CancellationToken::new(),
    )
}

impl MediaService {
    /// Remux in the same directory and replace only after verifying the new file.
    /// A recording with a different number of audio streams is left alone.
    pub fn write_audio_layout(
        &self,
        source: &Path,
        layout: &AudioLayout,
        cancel: &CancellationToken,
    ) -> Result<(), MediaError> {
        let (source, format) = self.resolve(source)?;
        let original = std::fs::metadata(&source)?;
        if AudioLayout::from_tag(&layout.to_tag()).as_ref() != Some(layout) {
            return Err(MediaError::InvalidSource("Invalid recording audio layout"));
        }
        let before = self.probe_chapters(&source, format, cancel)?;
        if before.audio_count() != layout.streams.len() {
            return Err(MediaError::InvalidSource("Audio stream count does not match the layout"));
        }
        if before.audio_layout_matches(format, layout) {
            return Ok(());
        }
        let parent = source.parent().expect("resolved recording has a parent");
        let temporary = tempfile::Builder::new()
            .prefix(".shadowless-layout-")
            .tempfile_in(parent)?;
        let mut command = Command::new(&self.tools.ffmpeg);
        command.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-xerror",
            "-copyts",
        ]);
        input_options(&mut command, format);
        command.arg("-i").arg(&source);
        command.args([
            "-map",
            "0",
            "-map_metadata",
            "0",
            "-map_chapters",
            "0",
            "-c",
            "copy",
            "-copy_unknown",
            "-avoid_negative_ts",
            "disabled",
        ]);
        if format.input == "mov" {
            command.args(["-write_tmcd", "0", "-movflags", "+faststart"]);
        } else if format.output == "matroska" {
            command.args(["-default_mode", "passthrough"]);
        }
        for track in before
            .streams
            .iter()
            .filter(|track| before.is_chapter_track(track, format))
        {
            command.args(["-map", &format!("-0:{}", track.index)]);
        }
        before.map_mp4_track_titles(&mut command, format);
        map_layout(&mut command, format, Some(layout));
        command
            .args(["-f", format.output, "-y"])
            .arg(temporary.path());
        crate::chapters::run_to_file(command, cancel)?;
        let after = self.probe_chapters(temporary.path(), format, cancel)?;
        if !before.preserves_layout_remux(&after, format)?
            || !after.audio_layout_matches(format, layout)
        {
            return Err(MediaError::InvalidSource(
                "Audio layout remux failed verification",
            ));
        }
        temporary
            .as_file()
            .set_permissions(original.permissions())?;
        temporary.as_file().sync_all()?;
        cancel.check()?;
        let latest = std::fs::metadata(&source)?;
        if latest.len() != original.len() || latest.modified()? != original.modified()? {
            return Err(MediaError::InvalidSource(
                "Recording changed during audio layout embedding",
            ));
        }
        replace_export(temporary.into_temp_path(), &source)
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_keeps_distinct_keys_for_a_disabled_app_and_a_literal_off_title() {
        let layout = AudioLayout {
            version: 1,
            groups: vec![LayoutGroup { id: "pc".into(), name: "PC".into(), individual: true }],
            streams: ["off:App (off): Browser", "app:App (off): Browser"].into_iter()
                .enumerate().map(|(i, key)| LayoutStream {
                    audio_index: i as u32, group_id: "pc".into(), sources: vec![key.into()],
                }).collect(),
        };
        let decoded = AudioLayout::from_tag(&layout.to_tag()).unwrap();
        assert_eq!(decoded, layout);
        assert_eq!(decoded.title(&decoded.streams[0]), "App (off): Browser");
        assert_eq!(source_title("app:App (off): Old browser"), Some("App (off): Old browser"));
    }

    #[test]
    fn legacy_tag_round_trips_without_changing_titles_or_sources() {
        let records = "G:pc,PC,c;S:0,pc,system+mic";
        let tag = format!("v1;{records};E:{}", records.len());
        let layout = AudioLayout::from_tag(&tag).unwrap();
        assert_eq!(layout.to_tag(), tag);
        assert_eq!(layout.title(&layout.streams[0]), "PC");
        assert_eq!(layout.streams[0].sources, ["system", "mic"]);
    }

    #[test]
    fn only_fixed_recording_categories_allow_an_empty_source_list() {
        let titles = ["PC", "Game", "Chat", "Music", "Microphone"];
        let mut layout = AudioLayout {
            version: AudioLayout::RECORDING_CATEGORIES_VERSION,
            groups: titles.iter().map(|title| LayoutGroup::recording_category(title).unwrap()).collect(),
            streams: Vec::new(),
        };
        for (index, group) in layout.groups.iter().enumerate() {
            layout.streams.push(LayoutStream { audio_index: index as u32, group_id: group.id.clone(), sources: Vec::new() });
        }
        let parsed = AudioLayout::from_tag(&layout.to_tag()).unwrap();
        assert_eq!(parsed, layout);
        assert_eq!(parsed.streams.iter().map(|stream| parsed.title(stream)).collect::<Vec<_>>(), titles);

        for invalid in [
            LayoutGroup { id: "browser".into(), name: "Browser".into(), individual: false },
            LayoutGroup { id: "pc".into(), name: "Music".into(), individual: false },
            LayoutGroup { id: "pc".into(), name: "PC".into(), individual: true },
        ] {
            let mut wrong = layout.clone();
            wrong.streams[0].group_id = invalid.id.clone();
            wrong.groups[0] = invalid;
            assert!(AudioLayout::from_tag(&wrong.to_tag()).is_none());
        }
        layout.streams[0].sources.push(ANONYMOUS_MIX.into());
        assert!(AudioLayout::from_tag(&layout.to_tag()).is_some());
        layout.streams[1].sources.push(ANONYMOUS_MIX.into());
        assert!(AudioLayout::from_tag(&layout.to_tag()).is_none());
        layout.version = 1;
        layout.streams[1].sources.clear();
        assert!(AudioLayout::from_tag(&layout.to_tag()).is_none());
    }
}

//! The tags a compressed recording gets (TASK-54): the title is the date and
//! time the recording started, the album the name of its profile, and the
//! artist the app itself. Players, phones and screen readers show them instead
//! of the file name. WAV files get none.
//!
//! Opus and FLAC hold them as Vorbis comments (`TITLE=…`), MP3 as an ID3v2.3
//! tag in front of the first frame, with UTF-16 text: the version and the
//! encoding that Windows Explorer and most players read, Cyrillic included.

use serde::{Deserialize, Serialize};

/// The artist of every recording.
pub const ARTIST: &str = "AudioCaptor";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tags {
    /// For example `2026-11-28 14:05`, or `mic 2026-11-28 14:05` for one of
    /// the two files of a recording: the start of its file name.
    pub title: String,
    /// The name of the profile.
    pub album: String,
}

impl Tags {
    /// The tags of a file of a recording that started at `started` (as
    /// `YYYY-MM-DD hh:mm`). `file` is the name the profile gives the file
    /// (`mic`, `loopback`, `mix`) when the recording writes two of them, so
    /// the titles tell the two apart as their names do.
    pub fn new(profile: &str, started: &str, file: Option<&str>) -> Self {
        let title = match file {
            Some(file) => format!("{file} {started}"),
            None => started.to_string(),
        };
        Self {
            title,
            album: profile.to_string(),
        }
    }

    /// The fields to write, as (Vorbis comment name, ID3 frame, value); empty
    /// ones are left out. A job from the queue of an older version has none
    /// but the artist.
    fn fields(&self) -> impl Iterator<Item = (&'static str, &'static [u8; 4], &str)> {
        [
            ("TITLE", b"TIT2", self.title.as_str()),
            ("ALBUM", b"TALB", self.album.as_str()),
            ("ARTIST", b"TPE1", ARTIST),
        ]
        .into_iter()
        .filter(|(_, _, value)| !value.is_empty())
    }

    /// The Vorbis comments, `NAME=value` in UTF-8, for Opus and FLAC.
    pub fn vorbis_comments(&self) -> Vec<String> {
        self.fields()
            .map(|(name, _, value)| format!("{name}={value}"))
            .collect()
    }

    /// The ID3v2.3 tag that starts an MP3 file.
    pub fn id3v2(&self) -> Vec<u8> {
        let mut frames = Vec::new();
        for (_, id, value) in self.fields() {
            // Encoding 1: UTF-16 with a byte order mark.
            let mut text = vec![1u8, 0xff, 0xfe];
            text.extend(value.encode_utf16().flat_map(u16::to_le_bytes));
            frames.extend_from_slice(id);
            frames.extend_from_slice(&(text.len() as u32).to_be_bytes());
            frames.extend_from_slice(&[0, 0]); // no frame flags
            frames.extend_from_slice(&text);
        }
        let mut tag = b"ID3\x03\x00\x00".to_vec(); // version 2.3, no flags
        tag.extend_from_slice(&synchsafe(frames.len() as u32));
        tag.extend_from_slice(&frames);
        tag
    }
}

/// A size in the header of an ID3 tag: seven bits a byte.
fn synchsafe(size: u32) -> [u8; 4] {
    [
        (size >> 21) as u8 & 0x7f,
        (size >> 14) as u8 & 0x7f,
        (size >> 7) as u8 & 0x7f,
        size as u8 & 0x7f,
    ]
}

/// The text frames of an ID3v2.3 tag as written by `Tags::id3v2`: frame id and
/// value. Tests read tags back with it.
#[cfg(test)]
pub(crate) fn read_id3v2(bytes: &[u8]) -> Vec<(String, String)> {
    assert_eq!(&bytes[..6], b"ID3\x03\x00\x00");
    let size = bytes[6..10]
        .iter()
        .fold(0usize, |size, &b| (size << 7) | usize::from(b));
    let mut frames = Vec::new();
    let mut at = 10;
    while at < 10 + size {
        let id = String::from_utf8(bytes[at..at + 4].to_vec()).unwrap();
        let len = u32::from_be_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let text = &bytes[at + 10..at + 10 + len];
        assert_eq!(&text[..3], &[1, 0xff, 0xfe]);
        let units: Vec<u16> = text[3..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        frames.push((id, String::from_utf16(&units).unwrap()));
        at += 10 + len;
    }
    assert_eq!(at, 10 + size);
    frames
}

/// The tags the tests give their jobs: a Cyrillic profile name, as many
/// profiles have.
#[cfg(test)]
pub(crate) fn test_tags() -> Tags {
    Tags::new("Лекції «Ї»", "2026-11-28 14:05", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_the_start_and_names_the_file_when_there_are_two() {
        let one = Tags::new("Подкаст", "2026-11-28 14:05", None);
        assert_eq!(one.title, "2026-11-28 14:05");
        assert_eq!(one.album, "Подкаст");
        let two = Tags::new("Подкаст", "2026-11-28 14:05", Some("mic"));
        assert_eq!(two.title, "mic 2026-11-28 14:05");
    }

    #[test]
    fn vorbis_comments_hold_title_album_and_artist() {
        assert_eq!(
            test_tags().vorbis_comments(),
            [
                "TITLE=2026-11-28 14:05",
                "ALBUM=Лекції «Ї»",
                "ARTIST=AudioCaptor"
            ]
        );
        // A job queued by an older version has only the artist.
        assert_eq!(Tags::default().vorbis_comments(), ["ARTIST=AudioCaptor"]);
    }

    #[test]
    fn id3_tag_holds_the_same_fields_in_utf16() {
        let tag = test_tags().id3v2();
        assert_eq!(
            read_id3v2(&tag),
            [
                ("TIT2".to_string(), "2026-11-28 14:05".to_string()),
                ("TALB".to_string(), "Лекції «Ї»".to_string()),
                ("TPE1".to_string(), "AudioCaptor".to_string()),
            ]
        );
    }

    #[test]
    fn id3_size_takes_seven_bits_a_byte() {
        assert_eq!(synchsafe(0), [0, 0, 0, 0]);
        assert_eq!(synchsafe(127), [0, 0, 0, 127]);
        assert_eq!(synchsafe(128), [0, 0, 1, 0]);
        assert_eq!(synchsafe(300), [0, 0, 2, 44]);
    }
}

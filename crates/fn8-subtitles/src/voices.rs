//! The voices that fn8 remembers (`design/v2/spec.md` section 22.10): a name with voice prints,
//! in 1 file next to the library database (`voices.json`). A print is a list of numbers that
//! the voice model makes from a voice: no sound, and nobody can play it. fn8 never sends a
//! voice; the file stays on this PC.
//!
//! - A voice gets its prints from the clips whose speakers point to it (`Speaker::voice`):
//!   [`VoiceStore::sync_clip`] runs after each write of the edits of a clip, so a rename, a
//!   merge, `Not Mira` and their `Undo` change the voice the same way. A clip adds at most 1
//!   print per voice; a voice keeps its [`MAX_PRINTS`] newest prints. A voice stays in the
//!   list until the user removes it, also with no print (`Not Mira` keeps `Mira`, rule 6).
//! - The owner has a voice of its own ([`VoiceStore::own`]), from the `Mic` track of each clip
//!   with subtitles. It is the first row of the list.
//! - `Remove` and `Remove all` delete at once; [`VoiceStore::undo_remove`] brings the voices
//!   back within [`REMOVE_UNDO`](crate::REMOVE_UNDO).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fn8_types::edit::{Subtitles, Transcript, speaker_color};
use serde::{Deserialize, Serialize};

use crate::assign::{Exclusion, VoiceCandidate, normalized};
use crate::manager::REMOVE_UNDO;

/// The most prints of one voice: the newest stay.
pub const MAX_PRINTS: usize = 20;
/// The name of the voices file next to the library database.
pub const VOICES_FILE: &str = "voices.json";
/// The ID of the voice of the owner.
pub const OWN_VOICE_ID: &str = "own";

/// The ID of the voice with the name `name`: `v` and 12 hex digits of the SHA-256 of the
/// name in lowercase, so a name gives the same ID each time.
pub fn voice_id(name: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(name.trim().to_lowercase().as_bytes());
    let hex: String = hash[..6].iter().map(|b| format!("{b:02x}")).collect();
    format!("v{hex}")
}

/// One print of a voice, from one clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipPrint {
    /// The clip (its path) that gave the print.
    pub clip: String,
    /// When fn8 took it, in Unix milliseconds.
    pub unix_ms: i64,
    /// The print (CAM++, 512 values).
    pub print: Vec<f32>,
}

/// A voice that fn8 remembers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    /// The ID (`Speaker::voice`).
    pub id: String,
    /// The name.
    pub name: String,
    /// The color of a recognized speaker, `#RRGGBB`.
    pub color: String,
    /// True for the voice of the owner.
    #[serde(default)]
    pub own: bool,
    /// The prints, the oldest first.
    pub prints: Vec<ClipPrint>,
}

/// A row of the list `Voices` (Settings > Subtitles): no prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    /// The ID.
    pub id: String,
    /// The name (`Mira`).
    pub name: String,
    /// The color, `#RRGGBB`.
    pub color: String,
    /// True for the voice of the owner (the first row).
    pub own: bool,
    /// The count of the clips with this voice (`14 clips`).
    pub clips: u32,
    /// The time of the last clip, in Unix milliseconds (`Sat 5 Dec`).
    pub last_unix_ms: i64,
}

impl Voice {
    fn info(&self) -> VoiceInfo {
        let mut clips: Vec<&str> = self.prints.iter().map(|p| p.clip.as_str()).collect();
        clips.sort_unstable();
        clips.dedup();
        VoiceInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            color: self.color.clone(),
            own: self.own,
            clips: clips.len() as u32,
            last_unix_ms: self.prints.iter().map(|p| p.unix_ms).max().unwrap_or(0),
        }
    }

    /// The mean of the prints, with length 1 (empty without a print).
    fn mean(&self) -> Vec<f32> {
        let Some(first) = self.prints.first() else {
            return Vec::new();
        };
        let dim = first.print.len();
        let mut sum = vec![0.0f32; dim];
        for p in self.prints.iter().filter(|p| p.print.len() == dim) {
            for (s, x) in sum.iter_mut().zip(normalized(&p.print)) {
                *s += x;
            }
        }
        normalized(&sum)
    }
}

/// The content of the file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct VoiceFile {
    voices: Vec<Voice>,
}

struct State {
    file: VoiceFile,
    /// The voices of the last `Remove`, for `Undo`, with the time of the remove.
    removed: Option<(Instant, Vec<Voice>)>,
}

/// The stored voices: in a file, or in memory (the mock backend and the tests).
pub struct VoiceStore {
    path: Option<PathBuf>,
    state: Mutex<State>,
    undo_time: Duration,
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The clip key of `path`.
pub fn clip_key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl VoiceStore {
    /// The voices in the file `path` (a missing file: no voices). A file that does not parse
    /// is kept as `voices.json.bad` and the store starts empty.
    pub fn open(path: PathBuf) -> Self {
        let file = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
                tracing::warn!(
                    "the voices file does not parse, so fn8 starts with no voices: {err}"
                );
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                VoiceFile::default()
            }),
            Err(_) => VoiceFile::default(),
        };
        Self::with(Some(path), file)
    }

    /// Voices in memory only.
    pub fn memory() -> Self {
        Self::with(None, VoiceFile::default())
    }

    fn with(path: Option<PathBuf>, file: VoiceFile) -> Self {
        VoiceStore {
            path,
            state: Mutex::new(State {
                file,
                removed: None,
            }),
            undo_time: REMOVE_UNDO,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, state: &State) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("json.part");
        std::fs::write(&part, serde_json::to_vec(&state.file)?)?;
        std::fs::rename(&part, path)
    }

    /// The list `Voices`: the owner first, then A to Z.
    pub fn list(&self) -> Vec<VoiceInfo> {
        let mut list: Vec<VoiceInfo> = self.lock().file.voices.iter().map(Voice::info).collect();
        list.sort_by_key(|v| (!v.own, v.name.to_lowercase()));
        list
    }

    /// The voices that the split can recognize: each voice with a print.
    pub fn candidates(&self) -> Vec<VoiceCandidate> {
        self.lock()
            .file
            .voices
            .iter()
            .filter(|v| !v.prints.is_empty())
            .map(|v| VoiceCandidate {
                id: v.id.clone(),
                name: v.name.clone(),
                color: v.color.clone(),
                own: v.own,
                print: v.mean(),
            })
            .collect()
    }

    /// The voice of the owner, if fn8 has one.
    pub fn own(&self) -> Option<VoiceInfo> {
        self.lock()
            .file
            .voices
            .iter()
            .find(|v| v.own)
            .map(Voice::info)
    }

    /// The voice with the name `name` (no case), for a name that the user types.
    pub fn find_by_name(&self, name: &str) -> Option<VoiceInfo> {
        let name = name.trim().to_lowercase();
        self.lock()
            .file
            .voices
            .iter()
            .find(|v| !v.own && v.name.to_lowercase() == name)
            .map(Voice::info)
    }

    /// The voice `id`.
    pub fn get(&self, id: &str) -> Option<VoiceInfo> {
        self.lock()
            .file
            .voices
            .iter()
            .find(|v| v.id == id)
            .map(Voice::info)
    }

    /// The voice for a name that the user gave a speaker of color `color`: the voice with
    /// that name, else a new voice with no print yet (its first print comes with
    /// [`VoiceStore::sync_clip`]). Returns its ID.
    pub fn voice_for_name(&self, name: &str, color: &str) -> std::io::Result<String> {
        if let Some(voice) = self.find_by_name(name) {
            return Ok(voice.id);
        }
        let mut state = self.lock();
        let base = voice_id(name);
        let mut id = base.clone();
        for n in 2.. {
            if state.file.voices.iter().all(|v| v.id != id) {
                break;
            }
            id = format!("{base}-{n}");
        }
        state.file.voices.push(Voice {
            id: id.clone(),
            name: name.trim().to_string(),
            color: color.to_string(),
            own: false,
            prints: Vec::new(),
        });
        self.save(&state)?;
        Ok(id)
    }

    /// Stores the prints of the clip `clip` (each earlier print of that clip goes away):
    /// each speaker with a voice gives the prints of its split speakers (`Speaker::found`) to
    /// that voice, and the owner (speaker 1 of the `Mic` track) to the voice of the owner with
    /// the name `own_name`. `None` subtitles (`Remove subtitles`) take the prints of the clip
    /// away. A voice with no print stays. Call it only with `Remember voices` on.
    pub fn sync_clip(
        &self,
        clip: &str,
        subtitles: Option<&Subtitles>,
        transcript: Option<&Transcript>,
        own_name: &str,
    ) -> std::io::Result<()> {
        let now = now_unix_ms();
        let mut state = self.lock();
        let before = state.file.clone();
        for voice in &mut state.file.voices {
            voice.prints.retain(|p| p.clip != clip);
        }
        let split = transcript.and_then(|t| t.split.as_ref());
        if let (Some(subtitles), Some(split)) = (subtitles, split) {
            for speaker in &subtitles.speakers {
                let prints: Vec<&Vec<f32>> = split
                    .speakers
                    .iter()
                    .filter(|f| speaker.found.contains(&f.number) && !f.print.is_empty())
                    .map(|f| &f.print)
                    .collect();
                if prints.is_empty() {
                    continue;
                }
                let mut mean = vec![0.0f32; prints[0].len()];
                for p in &prints {
                    for (m, x) in mean.iter_mut().zip(normalized(p)) {
                        *m += x;
                    }
                }
                let print = normalized(&mean);
                let voice = if speaker.is_owner() {
                    if state.file.voices.iter().all(|v| !v.own) {
                        state.file.voices.push(Voice {
                            id: OWN_VOICE_ID.into(),
                            name: own_name.to_string(),
                            color: speaker_color(1).into(),
                            own: true,
                            prints: Vec::new(),
                        });
                    }
                    state.file.voices.iter_mut().find(|v| v.own)
                } else {
                    let Some(id) = &speaker.voice else { continue };
                    state.file.voices.iter_mut().find(|v| &v.id == id)
                };
                if let Some(voice) = voice {
                    if voice.own {
                        voice.name = own_name.to_string();
                    }
                    voice.prints.push(ClipPrint {
                        clip: clip.to_string(),
                        unix_ms: now,
                        print,
                    });
                    let extra = voice.prints.len().saturating_sub(MAX_PRINTS);
                    voice.prints.drain(..extra);
                }
            }
        }
        if state.file != before {
            self.save(&state)?;
        }
        Ok(())
    }

    /// The refused pairs of a clip (`Not Mira`) for a new split of it: the print of each
    /// speaker with refused voices.
    pub fn exclusions(subtitles: &Subtitles, transcript: &Transcript) -> Vec<Exclusion> {
        let Some(split) = &transcript.split else {
            return Vec::new();
        };
        subtitles
            .speakers
            .iter()
            .filter(|s| !s.not_voices.is_empty())
            .flat_map(|s| {
                split
                    .speakers
                    .iter()
                    .filter(|f| s.found.contains(&f.number) && !f.print.is_empty())
                    .map(|f| Exclusion {
                        print: f.print.clone(),
                        voices: s.not_voices.clone(),
                    })
            })
            .collect()
    }

    /// A new name for the voice `id` (the voice of the owner: `subtitles.own_name`).
    pub fn rename(&self, id: &str, name: &str) -> std::io::Result<bool> {
        let mut state = self.lock();
        let Some(voice) = state.file.voices.iter_mut().find(|v| v.id == id) else {
            return Ok(false);
        };
        voice.name = name.trim().to_string();
        self.save(&state)?;
        Ok(true)
    }

    /// `Remove` (the cross of a row) or `Remove all` (`ids` empty: each voice, also the
    /// owner's). Returns the count of removed voices. `Undo` works until the next remove or
    /// for [`REMOVE_UNDO`](crate::REMOVE_UNDO).
    pub fn remove(&self, ids: &[String]) -> std::io::Result<usize> {
        let mut state = self.lock();
        let (gone, kept): (Vec<Voice>, Vec<Voice>) = std::mem::take(&mut state.file.voices)
            .into_iter()
            .partition(|v| ids.is_empty() || ids.contains(&v.id));
        state.file.voices = kept;
        let count = gone.len();
        state.removed = Some((Instant::now(), gone));
        self.save(&state)?;
        Ok(count)
    }

    /// `Undo` of the last remove within [`REMOVE_UNDO`](crate::REMOVE_UNDO). Returns the
    /// count of voices that came back.
    pub fn undo_remove(&self) -> std::io::Result<usize> {
        let mut state = self.lock();
        let Some((at, voices)) = state.removed.take() else {
            return Ok(0);
        };
        if at.elapsed() > self.undo_time {
            return Ok(0);
        }
        let count = voices.len();
        for voice in voices {
            if state.file.voices.iter().all(|v| v.id != voice.id) {
                state.file.voices.push(voice);
            }
        }
        self.save(&state)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::edit::{
        FoundSpeaker, Speaker, SubtitleLine, SubtitleStyle, SubtitleWord, VoiceSplit, VoiceTrack,
    };

    use super::*;
    use crate::assign::cosine;

    fn print(axis: usize) -> Vec<f32> {
        let mut p = vec![0.1f32; 8];
        p[axis] = 1.0;
        p
    }

    /// A clip with the owner (1), Mira (2, voice `voice`) and Speaker 3, and its transcript.
    fn clip(voice: Option<&str>) -> (Subtitles, Transcript) {
        let line = |speaker: u8, start_ms: u32, track: VoiceTrack| SubtitleLine {
            start_ms,
            end_ms: start_ms + 1_000,
            words: vec![SubtitleWord {
                text: "gg".into(),
                start_ms,
                end_ms: start_ms + 300,
            }],
            track,
            speaker,
            unsure: None,
            share: None,
        };
        let lines = vec![
            line(1, 1_000, VoiceTrack::Mic),
            line(2, 3_000, VoiceTrack::Discord),
            line(3, 5_000, VoiceTrack::Discord),
        ];
        let found = |number: u8, track: VoiceTrack, axis: usize| FoundSpeaker {
            number,
            track,
            speech_ms: 1_000,
            print: print(axis),
            voice: None,
        };
        let transcript = Transcript {
            lines: lines.clone(),
            tracks: vec![VoiceTrack::Mic, VoiceTrack::Discord],
            split: Some(VoiceSplit {
                voices_found: 2,
                speakers: vec![
                    found(1, VoiceTrack::Mic, 0),
                    found(2, VoiceTrack::Discord, 1),
                    found(3, VoiceTrack::Discord, 2),
                ],
                segments: Vec::new(),
            }),
        };
        let mut subtitles = transcript.subtitles(SubtitleStyle::default()).unwrap();
        let mira: &mut Speaker = subtitles.speaker_mut(2).unwrap();
        mira.name = Some("Mira".into());
        mira.voice = voice.map(str::to_string);
        (subtitles, transcript)
    }

    #[test]
    fn a_named_speaker_and_the_owner_give_their_prints_and_undo_takes_them_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VOICES_FILE);
        let store = VoiceStore::open(path.clone());
        let id = store.voice_for_name("Mira", "#33E0FF").unwrap();
        assert_eq!(store.voice_for_name(" mira ", "#FFFFFF").unwrap(), id);
        let (subs, transcript) = clip(Some(&id));
        store
            .sync_clip("clips/Team wipe.mp4", Some(&subs), Some(&transcript), "Sam")
            .unwrap();
        let list = store.list();
        let rows: Vec<(&str, bool, u32)> = list
            .iter()
            .map(|v| (v.name.as_str(), v.own, v.clips))
            .collect();
        assert_eq!(rows, vec![("Sam", true, 1), ("Mira", false, 1)]);
        // The file has the prints; a new store reads them.
        let again = VoiceStore::open(path.clone());
        assert_eq!(again.list(), list);
        let mira = again.candidates().into_iter().find(|c| c.id == id).unwrap();
        assert!(cosine(&mira.print, &print(1)) > 0.99);
        // The same clip again: still 1 print (no double count).
        store
            .sync_clip("clips/Team wipe.mp4", Some(&subs), Some(&transcript), "Sam")
            .unwrap();
        assert_eq!(store.list()[1].clips, 1);
        // `Not Mira` (the speaker has no voice now): the print of this clip goes away, and
        // the voice `Mira` stays in the list. `Undo` writes the old edits: the print is back.
        let (refused, _) = clip(None);
        store
            .sync_clip(
                "clips/Team wipe.mp4",
                Some(&refused),
                Some(&transcript),
                "Sam",
            )
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[1].clips, 0);
        assert!(
            store.candidates().iter().all(|c| c.id != id),
            "no print, no match"
        );
        store
            .sync_clip("clips/Team wipe.mp4", Some(&subs), Some(&transcript), "Sam")
            .unwrap();
        assert_eq!(store.list()[1].clips, 1);
        // A removed voice is not made again by a later write of the clip.
        store.remove(std::slice::from_ref(&id)).unwrap();
        store
            .sync_clip("clips/Team wipe.mp4", Some(&subs), Some(&transcript), "Sam")
            .unwrap();
        assert!(store.get(&id).is_none());
    }

    #[test]
    fn remove_and_remove_all_with_undo_and_no_sound_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VOICES_FILE);
        let store = VoiceStore::open(path.clone());
        let id = store.voice_for_name("Mira", "#33E0FF").unwrap();
        let (subs, transcript) = clip(Some(&id));
        store
            .sync_clip("a.mp4", Some(&subs), Some(&transcript), "Sam")
            .unwrap();
        store
            .sync_clip("b.mp4", Some(&subs), Some(&transcript), "Sam")
            .unwrap();
        assert_eq!(store.list()[1].clips, 2);
        assert_eq!(store.remove(std::slice::from_ref(&id)).unwrap(), 1);
        assert_eq!(store.list().len(), 1);
        assert_eq!(
            VoiceStore::open(path.clone()).list().len(),
            1,
            "deleted at once"
        );
        assert_eq!(store.undo_remove().unwrap(), 1);
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.undo_remove().unwrap(), 0, "1 undo for 1 remove");
        assert_eq!(
            store.remove(&[]).unwrap(),
            2,
            "Remove all takes the owner too"
        );
        assert!(store.list().is_empty());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("Mira"), "{text}");
        assert!(store.rename("nothing", "x").is_ok_and(|done| !done));
    }

    #[test]
    fn a_broken_file_is_kept_aside_and_the_store_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VOICES_FILE);
        std::fs::write(&path, b"{not json").unwrap();
        let store = VoiceStore::open(path.clone());
        assert!(store.list().is_empty());
        assert!(dir.path().join("voices.json.bad").exists());
    }

    #[test]
    fn exclusions_carry_the_print_of_the_refused_speaker() {
        let (mut subs, transcript) = clip(None);
        subs.speaker_mut(2).unwrap().not_voices = vec!["v1".into()];
        let ex = VoiceStore::exclusions(&subs, &transcript);
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].voices, vec!["v1".to_string()]);
        assert_eq!(ex[0].print, print(1));
    }
}

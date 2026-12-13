// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Captured-frame evidence for the title-boot milestone.
//!
//! Authority: SCOPE.md, milestone C5 (First title boots), and its gate - the
//! Boots column filled for a title with a captured frame beside it; Brief 044,
//! machine.boot_title, Constraints and deliverables.
//!
//! This module compares presented frames and nothing else. It never reads ROM
//! or disc bytes, never names a title and never claims what a picture shows. It
//! reports where a captured sequence stopped changing, whether that still
//! picture differs from the first captured frame, and which file holds it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Consecutive equal frames that count as a settled picture.
pub const SETTLED_FRAMES: usize = 3;

/// The suffix a captured frame carries.
pub const FRAME_SUFFIX: &str = ".ppm";
/// A name holding this is a copy of the last frame, not a frame of its own.
pub const LATEST_MARKER: &str = ".latest";

/// What a captured frame sequence shows about the machine's progress.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TitleScreen {
    /// Frames examined, in capture order.
    pub frames: usize,
    /// The first frame that differs from the first captured frame.
    pub changed_at: Option<usize>,
    /// Index of the first frame of the first settled run.
    pub settled: Option<usize>,
    /// The settled frame differs from the first captured frame.
    pub settled_differs: bool,
    /// Every frame from the settled one onwards is the settled picture.
    pub steady_to_end: bool,
    /// The last captured frame differs from the first captured frame.
    pub final_differs: bool,
}

impl TitleScreen {
    /// The machine came to rest on a picture it did not start with.
    ///
    /// This is evidence, not a verdict: a boot animation also changes the
    /// picture, so only the operator, looking at the kept frame and at the
    /// drive reads the launcher reports, can say what the picture shows.
    pub fn settled_on_a_new_picture(&self) -> bool {
        self.settled.is_some() && self.settled_differs
    }
}

/// Find the first run of SETTLED_FRAMES equal frames that shows a picture the
/// machine did not start with.
///
/// Frames are compared byte for byte; no digest, tolerance or interpolation
/// stands in for the captured image. The closure yields the next frame, or
/// None at the end of the sequence.
///
/// Authority: SCOPE.md, milestone C5, its gate; Brief 044, machine.boot_title.
pub fn analyse(mut next: impl FnMut() -> Option<Vec<u8>>) -> TitleScreen {
    // A settled run is the machine holding one picture still. The run that
    // matters is the first one showing a picture the machine did not start
    // with: the opening picture is itself held still for many frames, so
    // the first still run is usually the machine's own, not a title's.
    let Some(first) = next() else {
        return TitleScreen::default();
    };
    let mut previous = first.clone();
    let mut settled_bytes: Option<Vec<u8>> = None;
    let mut index = 0usize;
    let mut run_start = 0usize;
    let mut run = 1usize;
    let mut changed_after_settling = false;
    let mut screen = TitleScreen {
        frames: 1,
        ..TitleScreen::default()
    };
    while let Some(frame) = next() {
        index += 1;
        screen.frames += 1;
        if screen.changed_at.is_none() && frame != first {
            screen.changed_at = Some(index);
        }
        if frame == previous {
            run += 1;
        } else {
            // The run that just ended held one picture from run_start.
            if settled_bytes.is_none() && run >= SETTLED_FRAMES && previous != first {
                screen.settled = Some(run_start);
                screen.settled_differs = true;
                settled_bytes = Some(previous.clone());
            }
            run_start = index;
            run = 1;
        }
        if let Some(settled) = &settled_bytes {
            if frame != *settled {
                changed_after_settling = true;
            }
        }
        previous = frame;
    }
    // The capture ends inside a run; the same test applies to it.
    if settled_bytes.is_none() && run >= SETTLED_FRAMES && previous != first {
        screen.settled = Some(run_start);
        screen.settled_differs = true;
        settled_bytes = Some(previous.clone());
    }
    screen.steady_to_end = settled_bytes.is_some() && !changed_after_settling;
    screen.final_differs = previous != first;
    screen
}

/// The captured frames in a headless output directory, in capture order.
///
/// Authority: Brief 033, front.main, What it does (headless capture).
pub fn captured_frames(dir: &Path) -> io::Result<Vec<PathBuf>> {
    // The capture's own file names are the only ordering authority: the
    // files are sorted by name. A "latest" copy repeats the last frame, so
    // counting it would invent a frame the machine never presented.
    let mut frames = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(FRAME_SUFFIX) && !name.contains(LATEST_MARKER) {
            frames.push(entry.path());
        }
    }
    frames.sort();
    Ok(frames)
}

/// Analyse the frames captured in a headless output directory.
///
/// Authority: SCOPE.md, milestone C5, its gate; Brief 044, machine.boot_title.
pub fn analyse_dir(dir: &Path) -> io::Result<(TitleScreen, Option<PathBuf>)> {
    // The settled frame's file is returned with the analysis so a caller can
    // keep that one picture as the evidence beside the compatibility table.
    let frames = captured_frames(dir)?;
    let mut index = 0usize;
    let mut failure: Option<io::Error> = None;
    let screen = analyse(|| {
        let path = frames.get(index)?;
        index += 1;
        match fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                // A frame that cannot be read ends the analysis with the
                // reason, rather than quietly shortening the capture.
                failure = Some(error);
                None
            }
        }
    });
    if let Some(error) = failure {
        return Err(error);
    }
    let settled = screen
        .settled
        .and_then(|settled| frames.get(settled).cloned());
    Ok((screen, settled))
}

/// What a captured PPM says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameFacts {
    /// Picture width in pixels.
    pub width: usize,
    /// Picture height in pixels.
    pub height: usize,
    /// Distinct RGB triples in the picture.
    pub colours: usize,
    /// Every pixel of the picture is black.
    pub black: bool,
}

/// Read a captured P6 PPM and report its dimensions, its distinct colours and
/// whether it is black.
///
/// The capture is the launcher's own output (Brief 033, front.main, What it
/// does); this reads it back and says what the file contains. It does not
/// interpret the picture.
///
/// Authority: Brief 033, front.main, What it does (headless capture);
/// Brief 044, machine.boot_title, Constraints and deliverables.
pub fn frame_facts(path: &Path) -> io::Result<FrameFacts> {
    // The launcher writes P6 RGB8 with a maximum value of 255. Any other
    // shape is refused rather than counted wrongly.
    let bytes = fs::read(path)?;
    let mut cursor = 0usize;
    let magic = next_token(&bytes, &mut cursor)?;
    if magic != "P6" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "captured frame is not a P6 PPM",
        ));
    }
    let width = next_token(&bytes, &mut cursor)?
        .parse::<usize>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad picture width"))?;
    let height = next_token(&bytes, &mut cursor)?
        .parse::<usize>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad picture height"))?;
    let maximum = next_token(&bytes, &mut cursor)?
        .parse::<u32>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad maximum value"))?;
    if maximum != 255 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "captured frame is not 8-bit",
        ));
    }
    // The header ends with a single whitespace byte; the pixels follow it.
    if !bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "captured frame has no pixel data after its header",
        ));
    }
    cursor += 1;
    let pixels = bytes
        .get(cursor..)
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "truncated picture"))?;
    let expected = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "picture is too large"))?;
    if pixels.len() != expected {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "captured frame does not hold the pixels its header states",
        ));
    }
    let mut colours = std::collections::HashSet::new();
    let mut black = true;
    for index in 0..pixels.len() / 3 {
        let pixel = &pixels[index * 3..index * 3 + 3];
        colours.insert([pixel[0], pixel[1], pixel[2]]);
        black &= pixel == [0, 0, 0];
    }
    Ok(FrameFacts {
        width,
        height,
        colours: colours.len(),
        black,
    })
}

/// The next whitespace-separated header token, skipping comments.
///
/// Authority: Brief 033, front.main, What it does (headless capture).
fn next_token<'a>(bytes: &'a [u8], cursor: &mut usize) -> io::Result<&'a str> {
    // The PPM header is plain text; a comment runs to the end of its line.
    loop {
        while bytes.get(*cursor).is_some_and(u8::is_ascii_whitespace) {
            *cursor += 1;
        }
        if bytes.get(*cursor) == Some(&b'#') {
            while *cursor < bytes.len() && bytes[*cursor] != b'\n' {
                *cursor += 1;
            }
            continue;
        }
        break;
    }
    let start = *cursor;
    while bytes
        .get(*cursor)
        .is_some_and(|byte| !byte.is_ascii_whitespace())
    {
        *cursor += 1;
    }
    let token = bytes
        .get(start..*cursor)
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "truncated PPM header"))?;
    std::str::from_utf8(token)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "PPM header is not text"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(byte: u8) -> Vec<u8> {
        vec![byte; 4]
    }

    fn sequence(frames: Vec<Vec<u8>>) -> TitleScreen {
        let mut index = 0;
        analyse(|| {
            let frame = frames.get(index)?;
            index += 1;
            Some(frame.clone())
        })
    }

    #[test]
    fn a_changing_sequence_has_no_settled_run() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        let screen = sequence(vec![frame(1), frame(2), frame(3), frame(4), frame(5)]);
        assert_eq!(screen.frames, 5);
        assert_eq!(screen.changed_at, Some(1));
        assert_eq!(screen.settled, None);
        assert!(!screen.settled_on_a_new_picture());
    }

    #[test]
    fn a_still_picture_after_the_animation_is_found() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        let screen = sequence(vec![
            frame(1),
            frame(2),
            frame(3),
            frame(4),
            frame(4),
            frame(4),
            frame(4),
        ]);
        assert_eq!(screen.frames, 7);
        assert_eq!(screen.changed_at, Some(1));
        assert_eq!(screen.settled, Some(3));
        assert!(screen.settled_differs);
        assert!(screen.steady_to_end);
        assert!(screen.final_differs);
        assert!(screen.settled_on_a_new_picture());
    }

    #[test]
    fn the_opening_picture_held_still_is_not_the_new_screen() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        // The machine's own picture is held still for many frames before a
        // title draws; the still run that matters is the later one.
        let screen = sequence(vec![
            frame(1),
            frame(1),
            frame(1),
            frame(1),
            frame(2),
            frame(2),
            frame(2),
            frame(2),
        ]);
        assert_eq!(screen.changed_at, Some(4));
        assert_eq!(screen.settled, Some(4));
        assert!(screen.settled_differs);
        assert!(screen.steady_to_end);
        assert!(screen.settled_on_a_new_picture());
    }

    #[test]
    fn a_picture_that_never_changes_is_not_a_new_screen() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        let screen = sequence(vec![frame(7), frame(7), frame(7), frame(7)]);
        assert_eq!(screen.changed_at, None);
        assert_eq!(screen.settled, None);
        assert!(!screen.settled_differs);
        assert!(!screen.steady_to_end);
        assert!(!screen.final_differs);
        assert!(!screen.settled_on_a_new_picture());
    }

    #[test]
    fn fewer_frames_than_a_settled_run_is_not_settled() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        let screen = sequence(vec![frame(1), frame(2), frame(2)]);
        assert_eq!(screen.changed_at, Some(1));
        assert_eq!(screen.settled, None);
        assert!(!screen.settled_on_a_new_picture());
    }

    #[test]
    fn a_picture_that_changes_again_is_not_steady_to_the_end() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        let screen = sequence(vec![frame(1), frame(2), frame(2), frame(2), frame(9)]);
        assert_eq!(screen.settled, Some(1));
        assert!(screen.settled_differs);
        assert!(!screen.steady_to_end);
        assert!(screen.final_differs);
        assert!(screen.settled_on_a_new_picture());
    }

    #[test]
    fn an_empty_capture_reports_nothing() {
        //! Authority: SCOPE.md, milestone C5, its gate.
        let screen = sequence(Vec::new());
        assert_eq!(screen.frames, 0);
        assert_eq!(screen.changed_at, None);
        assert_eq!(screen.settled, None);
        assert!(!screen.settled_on_a_new_picture());
    }

    #[test]
    fn a_capture_directory_is_read_in_capture_order() {
        //! Authority: Brief 033, front.main, What it does (headless capture).
        let dir = std::env::temp_dir().join("retro3do-title-frames");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("frame-000001.ppm"), frame(1)).unwrap();
        fs::write(dir.join("frame-000002.ppm"), frame(2)).unwrap();
        fs::write(dir.join("notes.txt"), b"ignored").unwrap();
        let (screen, settled) = analyse_dir(&dir).unwrap();
        assert_eq!(screen.frames, 2);
        assert_eq!(screen.changed_at, Some(1));
        assert_eq!(screen.settled, None);
        assert_eq!(settled, None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_latest_copy_is_not_counted_as_a_frame() {
        //! Authority: Brief 033, front.main, What it does (headless capture).
        let dir = std::env::temp_dir().join("retro3do-title-latest");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("realrom-frame.0001.ppm"), frame(1)).unwrap();
        fs::write(dir.join("realrom-frame.latest.ppm"), frame(1)).unwrap();
        let (screen, settled) = analyse_dir(&dir).unwrap();
        assert_eq!(screen.frames, 1);
        assert_eq!(screen.settled, None);
        assert_eq!(settled, None);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn ppm(width: usize, height: usize, pixels: &[[u8; 3]]) -> Vec<u8> {
        let mut data = format!("P6\n{width} {height}\n255\n").into_bytes();
        for pixel in pixels {
            data.extend_from_slice(pixel);
        }
        data
    }

    #[test]
    fn a_captured_frame_reports_its_dimensions_colours_and_blackness() {
        //! Authority: Brief 044, machine.boot_title, Constraints and deliverables.
        let path = std::env::temp_dir().join("retro3do-title-frame.ppm");
        fs::write(
            &path,
            ppm(2, 2, &[[0, 0, 0], [0, 0, 0], [12, 34, 56], [12, 34, 56]]),
        )
        .unwrap();
        let facts = frame_facts(&path).unwrap();
        assert_eq!(facts.width, 2);
        assert_eq!(facts.height, 2);
        assert_eq!(facts.colours, 2);
        assert!(!facts.black);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn an_all_black_frame_is_reported_as_black() {
        //! Authority: Brief 044, machine.boot_title, Constraints and deliverables.
        let path = std::env::temp_dir().join("retro3do-title-black.ppm");
        fs::write(&path, ppm(2, 1, &[[0, 0, 0], [0, 0, 0]])).unwrap();
        let facts = frame_facts(&path).unwrap();
        assert_eq!(facts.colours, 1);
        assert!(facts.black);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_frame_that_is_not_a_captured_picture_is_refused() {
        //! Authority: Brief 044, machine.boot_title, Constraints and deliverables.
        let path = std::env::temp_dir().join("retro3do-title-bad.ppm");
        fs::write(&path, b"P6\n2 2\n255\nshort").unwrap();
        assert!(frame_facts(&path).is_err());
        fs::write(&path, b"P5\n2 2\n255\n").unwrap();
        assert!(frame_facts(&path).is_err());
        fs::remove_file(&path).unwrap();
    }
}

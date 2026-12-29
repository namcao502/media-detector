//! The few formats offered beside the one Download button; all of them stay in the full list.

use std::cmp::Reverse;

use media_core::services::DownloadTarget;

use super::format_row::FormatChoice;

/// Smaller ones only show when there is nothing better.
const MIN_HEIGHT: u32 = 360;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickPick {
    pub label: String,
    /// Where the format is in the full list.
    pub row: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuickPicks {
    pub options: Vec<QuickPick>,
    /// The option to start with.
    pub selected: usize,
}

fn height_of(choice: &FormatChoice) -> Option<u32> {
    match choice.target {
        DownloadTarget::Video { height, .. } => Some(height),
        _ => None,
    }
}

fn height_label(height: u32) -> String {
    match height {
        4320 => "8K".to_owned(),
        2160 => "4K".to_owned(),
        height => format!("{height}p"),
    }
}

/// One per height, highest first, starting on the best that every player can open.
pub fn video_picks(choices: &[FormatChoice]) -> QuickPicks {
    let mut heights: Vec<u32> = choices.iter().filter_map(height_of).collect();
    heights.sort_by_key(|height| Reverse(*height));
    heights.dedup();
    if heights.first().is_some_and(|best| *best >= MIN_HEIGHT) {
        heights.retain(|height| *height >= MIN_HEIGHT);
    }
    let row_for = |height: u32| {
        let rows = || {
            let all = choices.iter().enumerate();
            all.filter(move |(_, choice)| height_of(choice) == Some(height))
        };
        let widely_playable = rows().find(|(_, choice)| choice.is_h264());
        widely_playable
            .or_else(|| rows().next())
            .map(|(row, _)| row)
    };
    let options: Vec<QuickPick> = heights
        .into_iter()
        .filter_map(|height| {
            let label = height_label(height);
            row_for(height).map(|row| QuickPick { label, row })
        })
        .collect();
    let selected = options
        .iter()
        .position(|option| choices[option.row].is_h264())
        .unwrap_or(0);
    QuickPicks { options, selected }
}

/// MP3, then the best original sound.
pub fn audio_picks(choices: &[FormatChoice]) -> QuickPicks {
    let mp3 = choices.iter().position(|c| c.target == DownloadTarget::Mp3);
    let original = choices.iter().position(|choice| choice.is_recommended);
    let options = [mp3, original].into_iter().flatten();
    QuickPicks {
        options: options
            .map(|row| QuickPick {
                label: choices[row].ext.clone(),
                row,
            })
            .collect(),
        selected: 0,
    }
}

#[cfg(test)]
mod tests;

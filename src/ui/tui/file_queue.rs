use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::commands::common::{parse_path_list, sort_paths_naturally};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct QueueItem {
    source: String,
    display_name: String,
    full_path: String,
    validation: QueueItemValidation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum QueueItemValidation {
    Ready,
    Error(String),
}

impl QueueItem {
    pub(super) fn display_name(&self) -> &str {
        &self.display_name
    }

    pub(super) fn full_path(&self) -> &str {
        &self.full_path
    }

    pub(super) fn validation(&self) -> &QueueItemValidation {
        &self.validation
    }

    pub(super) fn is_valid(&self) -> bool {
        matches!(self.validation, QueueItemValidation::Ready)
    }
}

#[derive(Debug, Clone)]
pub(super) struct FileQueue {
    command: String,
    input: String,
    items: Vec<QueueItem>,
    original_order: Vec<String>,
    selected_index: usize,
    message: String,
}

impl FileQueue {
    pub(super) fn new(command: &str) -> Self {
        Self {
            command: command.to_string(),
            input: String::new(),
            items: Vec::new(),
            original_order: Vec::new(),
            selected_index: 0,
            message: "Paste or drag files, then press Enter to continue.".to_string(),
        }
    }

    pub(super) fn command(&self) -> &str {
        &self.command
    }

    pub(super) fn input(&self) -> &str {
        &self.input
    }

    pub(super) fn items(&self) -> &[QueueItem] {
        &self.items
    }

    pub(super) fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub(super) fn selected_item(&self) -> Option<&QueueItem> {
        self.items.get(self.selected_index)
    }

    pub(super) fn message(&self) -> &str {
        &self.message
    }

    pub(super) fn invalid_count(&self) -> usize {
        self.items.iter().filter(|item| !item.is_valid()).count()
    }

    pub(super) fn push_char(&mut self, ch: char) {
        self.input.push(ch);
        self.auto_ingest_complete_quoted_paths();
    }

    pub(super) fn backspace(&mut self) {
        let _ = self.input.pop();
    }

    pub(super) fn clear_input(&mut self) {
        self.input.clear();
    }

    pub(super) fn paste(&mut self, value: &str) {
        self.input.push_str(value);
        self.commit_input();
    }

    pub(super) fn commit_input(&mut self) {
        let parsed = parse_path_list(&self.input);
        self.input.clear();

        if parsed.is_empty() {
            self.message =
                "No file path detected. Paste or drag files into this screen.".to_string();
            return;
        }

        self.add_sources(parsed);
    }

    pub(super) fn remove_selected(&mut self) {
        if self.items.is_empty() {
            return;
        }

        let removed = self.items.remove(self.selected_index);
        remove_source_once(&mut self.original_order, &removed.source);
        if self.selected_index >= self.items.len() && !self.items.is_empty() {
            self.selected_index = self.items.len() - 1;
        }
        self.refresh_display_names();
        self.message = queue_count_message(self.items.len(), self.invalid_count());
    }

    pub(super) fn select_previous(&mut self) {
        if self.items.is_empty() {
            return;
        }

        if self.selected_index == 0 {
            self.selected_index = self.items.len() - 1;
        } else {
            self.selected_index -= 1;
        }
    }

    pub(super) fn select_next(&mut self) {
        if self.items.is_empty() {
            return;
        }

        self.selected_index = (self.selected_index + 1) % self.items.len();
    }

    pub(super) fn select_first(&mut self) {
        if !self.items.is_empty() {
            self.selected_index = 0;
        }
    }

    pub(super) fn select_last(&mut self) {
        if !self.items.is_empty() {
            self.selected_index = self.items.len() - 1;
        }
    }

    pub(super) fn select_index(&mut self, index: usize) {
        if index < self.items.len() {
            self.selected_index = index;
        }
    }

    pub(super) fn move_selected_up(&mut self) {
        if self.selected_index == 0 || self.items.is_empty() {
            self.message = "Selected file is already at the top.".to_string();
            return;
        }

        self.items
            .swap(self.selected_index, self.selected_index - 1);
        self.selected_index -= 1;
        self.message = "Moved selected file up.".to_string();
    }

    pub(super) fn move_selected_down(&mut self) {
        if self.items.is_empty() || self.selected_index + 1 >= self.items.len() {
            self.message = "Selected file is already at the bottom.".to_string();
            return;
        }

        self.items
            .swap(self.selected_index, self.selected_index + 1);
        self.selected_index += 1;
        self.message = "Moved selected file down.".to_string();
    }

    pub(super) fn move_selected_first(&mut self) {
        if self.selected_index == 0 || self.items.is_empty() {
            self.message = "Selected file is already at the top.".to_string();
            return;
        }

        let item = self.items.remove(self.selected_index);
        self.items.insert(0, item);
        self.selected_index = 0;
        self.message = "Moved selected file to the top.".to_string();
    }

    pub(super) fn move_selected_last(&mut self) {
        if self.items.is_empty() || self.selected_index + 1 >= self.items.len() {
            self.message = "Selected file is already at the bottom.".to_string();
            return;
        }

        let item = self.items.remove(self.selected_index);
        self.items.push(item);
        self.selected_index = self.items.len() - 1;
        self.message = "Moved selected file to the bottom.".to_string();
    }

    pub(super) fn sort_natural(&mut self) {
        sort_items_naturally(&self.command, &mut self.items);
        self.selected_index = self.selected_index.min(self.items.len().saturating_sub(1));
        self.refresh_display_names();
        self.message = "Queue sorted naturally.".to_string();
    }

    pub(super) fn reset_order(&mut self) {
        self.items = self
            .original_order
            .iter()
            .map(|source| queue_item_from_source(&self.command, source))
            .collect();
        self.selected_index = self.selected_index.min(self.items.len().saturating_sub(1));
        self.refresh_display_names();
        self.message = "Queue reset to received order.".to_string();
    }

    pub(super) fn into_args(self) -> Vec<String> {
        let mut args = vec![self.command, "-i".to_string()];
        args.extend(self.items.into_iter().map(|item| item.source));
        args
    }

    pub(super) fn continue_args(&mut self) -> Option<Vec<String>> {
        if self.items.is_empty() {
            self.message = "Queue is empty. Add at least one file before continuing.".to_string();
            return None;
        }

        if let Some(index) = self.items.iter().position(|item| !item.is_valid()) {
            self.selected_index = index;
            self.message = format!(
                "Cannot continue: {} invalid file(s) in queue.",
                self.invalid_count()
            );
            return None;
        }

        Some(self.clone().into_args())
    }

    fn add_sources(&mut self, sources: Vec<String>) {
        self.original_order.extend(sources.iter().cloned());
        self.items.extend(
            sources
                .iter()
                .map(|source| queue_item_from_source(&self.command, source)),
        );
        self.sort_natural();

        if !self.items.is_empty() {
            self.selected_index = self.selected_index.min(self.items.len() - 1);
        }
        self.message = queue_count_message(self.items.len(), self.invalid_count());
    }

    fn auto_ingest_complete_quoted_paths(&mut self) {
        let (paths, remainder) = take_complete_quoted_paths(&self.input);
        if paths.is_empty() {
            return;
        }

        self.input = remainder;
        self.add_sources(paths);
    }

    fn refresh_display_names(&mut self) {
        let counts = display_name_counts(&self.items);
        for item in &mut self.items {
            let plain_name = file_name(Path::new(&item.source));
            item.display_name = if counts.get(&plain_name).copied().unwrap_or(0) > 1 {
                disambiguated_name(Path::new(&item.source))
            } else {
                plain_name
            };
        }
    }
}

fn display_name_counts(items: &[QueueItem]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for item in items {
        *counts
            .entry(file_name(Path::new(&item.source)))
            .or_insert(0) += 1;
    }
    counts
}

fn queue_item_from_source(command: &str, source: &str) -> QueueItem {
    let path = PathBuf::from(source);
    QueueItem {
        display_name: file_name(&path),
        full_path: source.to_string(),
        source: source.to_string(),
        validation: validate_source(command, &path),
    }
}

fn sort_items_naturally(command: &str, items: &mut Vec<QueueItem>) {
    let mut paths = items
        .iter()
        .map(|item| PathBuf::from(&item.source))
        .collect::<Vec<_>>();
    sort_paths_naturally(&mut paths);
    *items = paths
        .iter()
        .map(|path| queue_item_from_source(command, &path.to_string_lossy()))
        .collect();
}

fn validate_source(command: &str, path: &Path) -> QueueItemValidation {
    if !path.exists() {
        return QueueItemValidation::Error("File not found.".to_string());
    }

    match command {
        "merge" if !crate::has_pdf_extension(path) => {
            QueueItemValidation::Error("Expected a PDF file.".to_string())
        }
        "images-to-pdf" | "convert-image" if !crate::has_supported_image_extension(path) => {
            QueueItemValidation::Error(
                "Expected an image file: png, jpg, jpeg, bmp, gif, tif, or tiff.".to_string(),
            )
        }
        _ => QueueItemValidation::Ready,
    }
}

fn queue_count_message(total: usize, invalid: usize) -> String {
    if invalid == 0 {
        format!("Queue contains {total} file(s).")
    } else {
        format!("Queue contains {total} file(s), {invalid} invalid.")
    }
}

fn take_complete_quoted_paths(raw: &str) -> (Vec<String>, String) {
    let mut paths = Vec::new();
    let mut offset = 0usize;

    while offset < raw.len() {
        let Some((relative_index, ch)) = raw[offset..].char_indices().next() else {
            break;
        };
        let absolute_index = offset + relative_index;

        if ch.is_whitespace() || matches!(ch, ',' | ';') {
            offset = absolute_index + ch.len_utf8();
            continue;
        }

        if !matches!(ch, '"' | '\'') {
            return (paths, raw[absolute_index..].to_string());
        }

        let quote = ch;
        let content_start = absolute_index + quote.len_utf8();
        let mut closing_quote = None;
        for (relative_end, value) in raw[content_start..].char_indices() {
            if value == quote {
                closing_quote = Some(content_start + relative_end);
                break;
            }
        }

        let Some(content_end) = closing_quote else {
            return (paths, raw[absolute_index..].to_string());
        };

        paths.push(raw[content_start..content_end].to_string());
        offset = content_end + quote.len_utf8();
    }

    (paths, String::new())
}

fn remove_source_once(sources: &mut Vec<String>, source: &str) {
    if let Some(index) = sources.iter().position(|value| value == source) {
        sources.remove(index);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

fn disambiguated_name(path: &Path) -> String {
    let name = file_name(path);
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .unwrap_or("");

    if parent.is_empty() {
        name
    } else {
        format!("{parent}/{name}")
    }
}

pub(super) fn is_batch_command(command: &str) -> bool {
    matches!(command, "merge" | "images-to-pdf" | "convert-image")
}

#[cfg(test)]
mod tests {
    use super::{FileQueue, QueueItemValidation, is_batch_command};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn queue_displays_file_name_only() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/1.pdf""#);

        assert_eq!(queue.items()[0].display_name(), "1.pdf");
        assert_eq!(queue.items()[0].full_path(), "D:/ray/1.pdf");
    }

    #[test]
    fn queue_disambiguates_duplicate_file_names() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/1.pdf" "D:/archive/1.pdf""#);

        let names = queue
            .items()
            .iter()
            .map(|item| item.display_name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["archive/1.pdf", "ray/1.pdf"]);
    }

    #[test]
    fn queue_sorts_sources_naturally() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/10.pdf" "D:/ray/2.pdf""#);

        let names = queue
            .items()
            .iter()
            .map(|item| item.display_name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["2.pdf", "10.pdf"]);
    }

    #[test]
    fn character_by_character_dragged_quoted_paths_enter_queue_automatically() {
        let mut queue = FileQueue::new("merge");

        for ch in r#""D:/ray/08.pdf" "D:/ray/09.pdf" "D:/ray/10.pdf""#.chars() {
            queue.push_char(ch);
        }

        let names = queue
            .items()
            .iter()
            .map(|item| item.display_name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["08.pdf", "09.pdf", "10.pdf"]);
        assert!(queue.input().is_empty());
    }

    #[test]
    fn incomplete_quoted_path_stays_in_input_until_closed() {
        let mut queue = FileQueue::new("merge");

        for ch in r#""D:/ray/08.pdf"#.chars() {
            queue.push_char(ch);
        }

        assert!(queue.items().is_empty());
        assert_eq!(queue.input(), r#""D:/ray/08.pdf"#);
    }

    #[test]
    fn batch_command_detection_matches_queue_workflows() {
        assert!(is_batch_command("merge"));
        assert!(!is_batch_command("split"));
    }

    #[test]
    fn queue_home_and_end_update_selection() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/1.pdf" "D:/ray/2.pdf""#);
        queue.select_last();
        assert_eq!(queue.selected_index(), 1);

        queue.select_first();
        assert_eq!(queue.selected_index(), 0);
    }

    #[test]
    fn moving_selected_item_changes_output_order() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/1.pdf" "D:/ray/2.pdf" "D:/ray/3.pdf""#);
        queue.select_next();
        queue.move_selected_up();

        let args = queue.into_args();
        assert_eq!(
            &args[2..],
            &["D:/ray/2.pdf", "D:/ray/1.pdf", "D:/ray/3.pdf"]
        );
    }

    #[test]
    fn reset_order_restores_received_order() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/10.pdf" "D:/ray/2.pdf""#);

        let natural_names = queue
            .items()
            .iter()
            .map(|item| item.display_name())
            .collect::<Vec<_>>();
        assert_eq!(natural_names, vec!["2.pdf", "10.pdf"]);

        queue.reset_order();

        let received_names = queue
            .items()
            .iter()
            .map(|item| item.display_name())
            .collect::<Vec<_>>();
        assert_eq!(received_names, vec!["10.pdf", "2.pdf"]);
    }

    #[test]
    fn reset_order_does_not_restore_removed_files() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/10.pdf" "D:/ray/2.pdf""#);
        queue.remove_selected();
        queue.reset_order();

        let names = queue
            .items()
            .iter()
            .map(|item| item.display_name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["10.pdf"]);
    }

    #[test]
    fn missing_file_is_marked_invalid() {
        let mut queue = FileQueue::new("merge");

        queue.paste(r#""D:/ray/missing.pdf""#);

        assert_eq!(queue.invalid_count(), 1);
        assert!(matches!(
            queue.items()[0].validation(),
            QueueItemValidation::Error(_)
        ));
    }

    #[test]
    fn wrong_extension_is_marked_invalid_for_merge() {
        let file = temp_file("txt");
        fs::write(&file, b"not a pdf").expect("create temp file");
        let mut queue = FileQueue::new("merge");

        queue.paste(&quote_path(&file));

        assert_eq!(queue.invalid_count(), 1);
        assert!(matches!(
            queue.items()[0].validation(),
            QueueItemValidation::Error(message) if message == "Expected a PDF file."
        ));

        let _ = fs::remove_file(file);
    }

    #[test]
    fn valid_pdf_can_continue() {
        let file = temp_file("pdf");
        fs::write(&file, b"%PDF-1.7").expect("create temp file");
        let mut queue = FileQueue::new("merge");

        queue.paste(&quote_path(&file));

        assert_eq!(queue.invalid_count(), 0);
        assert!(queue.continue_args().is_some());

        let _ = fs::remove_file(file);
    }

    #[test]
    fn continue_focuses_first_invalid_file() {
        let valid = temp_file("pdf");
        fs::write(&valid, b"%PDF-1.7").expect("create temp file");
        let invalid = temp_file("txt");
        fs::write(&invalid, b"not a pdf").expect("create temp file");
        let mut queue = FileQueue::new("merge");

        queue.paste(&format!("{} {}", quote_path(&valid), quote_path(&invalid)));

        assert!(queue.continue_args().is_none());
        assert_eq!(
            queue.selected_item().unwrap().full_path(),
            invalid.to_string_lossy()
        );

        let _ = fs::remove_file(valid);
        let _ = fs::remove_file(invalid);
    }

    fn temp_file(extension: &str) -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "multus_tui_queue_{}_{}.{}",
            std::process::id(),
            suffix,
            extension
        ))
    }

    fn quote_path(path: &Path) -> String {
        format!(r#""{}""#, path.to_string_lossy())
    }
}

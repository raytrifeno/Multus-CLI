#[derive(Debug, Clone)]
pub(super) struct CommandForm {
    title: String,
    command: String,
    base_args: Vec<String>,
    fields: Vec<FormField>,
    selected_index: usize,
    message: String,
    has_error: bool,
}

#[derive(Debug, Clone)]
pub(super) struct FormField {
    label: &'static str,
    flag: &'static str,
    value: String,
    required: bool,
    include_when_empty: bool,
    secret: bool,
    help: &'static str,
}

impl CommandForm {
    pub(super) fn for_command(command: &str) -> Option<Self> {
        Self::from_base_args(vec![command.to_string()])
    }

    pub(super) fn from_base_args(base_args: Vec<String>) -> Option<Self> {
        let command = base_args.first()?.as_str();
        let fields = fields_for_command(command)?;
        Some(Self {
            title: title_for_command(command).to_string(),
            command: command.to_string(),
            base_args,
            fields,
            selected_index: 0,
            message: "Fill fields, then press Enter to run.".to_string(),
            has_error: false,
        })
    }

    pub(super) fn title(&self) -> &str {
        &self.title
    }

    pub(super) fn command(&self) -> &str {
        &self.command
    }

    pub(super) fn fields(&self) -> &[FormField] {
        &self.fields
    }

    pub(super) fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub(super) fn message(&self) -> &str {
        &self.message
    }

    pub(super) fn has_error(&self) -> bool {
        self.has_error
    }

    pub(super) fn push_char(&mut self, ch: char) {
        if let Some(field) = self.fields.get_mut(self.selected_index) {
            field.value.push(ch);
            self.has_error = false;
        }
    }

    pub(super) fn paste(&mut self, value: &str) {
        if let Some(field) = self.fields.get_mut(self.selected_index) {
            field.value.push_str(value.trim());
            self.has_error = false;
        }
    }

    pub(super) fn backspace(&mut self) {
        if let Some(field) = self.fields.get_mut(self.selected_index) {
            let _ = field.value.pop();
        }
    }

    pub(super) fn clear_current(&mut self) {
        if let Some(field) = self.fields.get_mut(self.selected_index) {
            field.value.clear();
        }
    }

    pub(super) fn select_previous(&mut self) {
        if self.fields.is_empty() {
            return;
        }

        if self.selected_index == 0 {
            self.selected_index = self.fields.len() - 1;
        } else {
            self.selected_index -= 1;
        }
    }

    pub(super) fn select_next(&mut self) {
        if !self.fields.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.fields.len();
        }
    }

    pub(super) fn select_first(&mut self) {
        if !self.fields.is_empty() {
            self.selected_index = 0;
        }
    }

    pub(super) fn select_last(&mut self) {
        if !self.fields.is_empty() {
            self.selected_index = self.fields.len() - 1;
        }
    }

    pub(super) fn submit(&mut self) -> Option<Vec<String>> {
        if let Some(index) = self
            .fields
            .iter()
            .position(|field| field.required && field.value.trim().is_empty())
        {
            self.selected_index = index;
            self.message = format!("{} is required.", self.fields[index].label);
            self.has_error = true;
            return None;
        }

        let mut args = self.base_args.clone();
        for field in &self.fields {
            if field.value.trim().is_empty() && !field.include_when_empty {
                continue;
            }

            args.push(field.flag.to_string());
            args.push(field.value.trim().to_string());
        }

        Some(args)
    }
}

impl FormField {
    pub(super) fn label(&self) -> &str {
        self.label
    }

    pub(super) fn value(&self) -> &str {
        &self.value
    }

    pub(super) fn display_value(&self) -> String {
        if self.secret && !self.value.is_empty() {
            "*".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        }
    }

    pub(super) fn required(&self) -> bool {
        self.required
    }

    pub(super) fn help(&self) -> &str {
        self.help
    }
}

fn fields_for_command(command: &str) -> Option<Vec<FormField>> {
    let fields = match command {
        "split" => vec![
            field("Input file", "-i", "", true, false, false, "PDF path."),
            field(
                "Pages",
                "-p",
                "",
                true,
                false,
                false,
                r#"Example: 1-5,8,10-12."#,
            ),
            field(
                "Output directory",
                "-o",
                "",
                false,
                true,
                false,
                "Empty uses the current directory.",
            ),
        ],
        "compress" => vec![
            field("Input file", "-i", "", true, false, false, "PDF path."),
            field(
                "Output",
                "-o",
                "",
                false,
                true,
                false,
                "Empty creates an automatic output filename.",
            ),
            field(
                "Level",
                "-l",
                "2",
                true,
                true,
                false,
                "1 light, 2 balanced, 3 aggressive.",
            ),
        ],
        "merge" => vec![field(
            "Output",
            "-o",
            "",
            false,
            true,
            false,
            "Empty saves as merged.pdf beside the first input.",
        )],
        "encrypt" => vec![
            field("Input file", "-i", "", true, false, false, "PDF path."),
            field("Password", "-p", "", true, false, true, "User password."),
            field(
                "Owner password",
                "--owner-password",
                "",
                false,
                false,
                true,
                "Empty uses the user password.",
            ),
            field(
                "Output",
                "-o",
                "",
                false,
                true,
                false,
                "Empty creates an automatic output filename.",
            ),
        ],
        "images-to-pdf" => vec![field(
            "Output",
            "-o",
            "",
            false,
            true,
            false,
            "Empty creates an automatic output filename.",
        )],
        "convert-image" => vec![
            field("Format", "-f", "jpg", true, true, false, "jpg or png."),
            field(
                "Output",
                "-o",
                "",
                false,
                true,
                false,
                "Single file: output path. Multiple files: output directory.",
            ),
        ],
        "watermark" => vec![
            field(
                "Input file",
                "-i",
                "",
                true,
                false,
                false,
                "PDF or DOCX path.",
            ),
            field(
                "Text",
                "-t",
                "CONFIDENTIAL",
                true,
                true,
                false,
                "Watermark text.",
            ),
            field(
                "Output",
                "-o",
                "",
                false,
                true,
                false,
                "Empty creates an automatic output filename.",
            ),
        ],
        "reorder" => vec![
            field("Input file", "-i", "", true, false, false, "PDF path."),
            field("Pages", "-p", "", true, false, false, r#"Example: 10,1-9."#),
            field(
                "Output",
                "-o",
                "",
                false,
                true,
                false,
                "Empty creates an automatic output filename.",
            ),
        ],
        _ => return None,
    };

    Some(fields)
}

fn field(
    label: &'static str,
    flag: &'static str,
    value: &'static str,
    required: bool,
    include_when_empty: bool,
    secret: bool,
    help: &'static str,
) -> FormField {
    FormField {
        label,
        flag,
        value: value.to_string(),
        required,
        include_when_empty,
        secret,
        help,
    }
}

fn title_for_command(command: &str) -> &'static str {
    match command {
        "split" => "Split pages",
        "compress" => "Compress file size",
        "merge" => "Merge output settings",
        "encrypt" => "Encrypt file",
        "images-to-pdf" => "Images to PDF settings",
        "convert-image" => "Convert image settings",
        "watermark" => "Add watermark",
        "reorder" => "Reorder pages",
        _ => "Command settings",
    }
}

#[cfg(test)]
mod tests {
    use super::CommandForm;

    #[test]
    fn required_field_blocks_submit() {
        let mut form = CommandForm::for_command("compress").expect("form");

        assert!(form.submit().is_none());
        assert!(form.has_error());
        assert_eq!(form.selected_index(), 0);
    }

    #[test]
    fn optional_empty_output_is_included_to_skip_prompt() {
        let mut form = CommandForm::from_base_args(vec![
            "merge".to_string(),
            "-i".to_string(),
            "a.pdf".to_string(),
        ])
        .expect("form");

        let args = form.submit().expect("args");

        assert_eq!(args, vec!["merge", "-i", "a.pdf", "-o", ""]);
    }

    #[test]
    fn secret_field_is_masked() {
        let mut form = CommandForm::for_command("encrypt").expect("form");
        form.select_next();
        form.push_char('s');
        form.push_char('3');

        assert_eq!(form.fields()[1].display_value(), "**");
    }
}

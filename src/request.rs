//! What the VM may ask the desktop to open.
//!
//! The VM is not trusted with more than a path: the desktop picks the host and
//! builds the VS Code command itself.

use std::fs;

use anyhow::{Context, Result, ensure};

#[derive(Debug, PartialEq)]
pub struct Request {
    folder: bool,
    /// Absolute path on the VM.
    path: String,
    /// `line` or `line:column` in a file.
    position: Option<String>,
}

impl Request {
    /// Make a request from `path`, `file:line` or `file:line:column`.
    pub fn from_argument(argument: &str) -> Result<Self> {
        let (path, position) = match fs::exists(argument) {
            Ok(true) => (argument, None),
            _ => split_position(argument),
        };
        let path = fs::canonicalize(path).with_context(|| format!("cannot open {path}"))?;
        let folder = path.is_dir();
        let path = path.to_str().context("the path is not valid UTF-8")?;
        let request = Self {
            folder,
            path: path.to_owned(),
            position: position.filter(|_| !folder).map(str::to_owned),
        };
        request.check()?;
        Ok(request)
    }

    /// One line of text, read back by `decode`.
    pub fn encode(&self) -> String {
        let kind = if self.folder { "folder" } else { "file" };
        let position = self.position.as_deref().unwrap_or_default();
        format!("{kind}\t{position}\t{}", self.path)
    }

    pub fn decode(line: &str) -> Result<Self> {
        let mut fields = line.splitn(3, '\t');
        let mut field = || fields.next().context("incomplete request");
        let kind = field()?;
        ensure!(
            matches!(kind, "folder" | "file"),
            "unknown request {kind:?}"
        );
        let position = field()?;
        let request = Self {
            folder: kind == "folder",
            position: Some(position.to_owned()).filter(|position| !position.is_empty()),
            path: field()?.to_owned(),
        };
        request.check()?;
        Ok(request)
    }

    fn check(&self) -> Result<()> {
        ensure!(self.path.starts_with('/'), "the path is not absolute");
        ensure!(
            !self.path.contains(char::is_control),
            "the path contains control characters"
        );
        if let Some(position) = &self.position {
            ensure!(is_position(position), "invalid position {position:?}");
        }
        Ok(())
    }

    /// Arguments of `code` that open the path on the host.
    pub fn code_arguments(&self, host: &str) -> Vec<String> {
        let uri = format!("vscode-remote://ssh-remote+{host}{}", encode(&self.path));
        match (self.folder, &self.position) {
            (true, _) => vec![format!("--folder-uri={uri}")],
            (false, None) => vec![format!("--file-uri={uri}")],
            (false, Some(position)) => {
                vec!["--goto".to_owned(), format!("--file-uri={uri}:{position}")]
            }
        }
    }
}

fn split_position(argument: &str) -> (&str, Option<&str>) {
    let colons = argument.rmatch_indices(':').take(2).map(|(index, _)| index);
    let split = colons
        .filter(|&index| is_position(&argument[index + 1..]))
        .last();
    match split {
        Some(index) => (&argument[..index], Some(&argument[index + 1..])),
        None => (argument, None),
    }
}

/// `12` or `12:3`
fn is_position(text: &str) -> bool {
    let number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    text.split(':').count() <= 2 && text.split(':').all(number)
}

/// Percent-encode a path for a URI.
fn encode(path: &str) -> String {
    path.bytes()
        .map(|byte| match byte {
            b'/' | b'-' | b'.' | b'_' | b'~' => char::from(byte).to_string(),
            _ if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_positions() {
        assert_eq!(split_position("a.rs:12"), ("a.rs", Some("12")));
        assert_eq!(split_position("a.rs:12:3"), ("a.rs", Some("12:3")));
        assert_eq!(split_position("a:b"), ("a:b", None));
        assert_eq!(split_position("a.rs:"), ("a.rs:", None));
    }

    #[test]
    fn survives_the_wire_and_becomes_a_uri() {
        let argument = format!("{}/src/main.rs:7", env!("CARGO_MANIFEST_DIR"));
        let request = Request::from_argument(&argument).expect("BUG: file exists");
        assert_eq!(
            Request::decode(&request.encode()).expect("BUG: valid"),
            request
        );

        let request = Request::decode("file\t7\t/a b/č#.rs").expect("BUG: valid");
        assert_eq!(
            request.code_arguments("vm"),
            [
                "--goto",
                "--file-uri=vscode-remote://ssh-remote+vm/a%20b/%C4%8D%23.rs:7"
            ]
        );
        let request = Request::decode("folder\t\t/a").expect("BUG: valid");
        assert_eq!(
            request.code_arguments("vm"),
            ["--folder-uri=vscode-remote://ssh-remote+vm/a"]
        );
    }

    #[test]
    fn rejects_bad_requests() {
        for line in [
            "",
            "run\t\t/a",
            "file\t\ta",
            "file\t1;x\t/a",
            "file\t\t/a\tb",
        ] {
            assert!(Request::decode(line).is_err(), "{line:?}");
        }
    }
}

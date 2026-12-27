use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Error, Result, text::is_safe_url};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// Folder name. Assigned by the store, never taken from an imported file.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    #[serde(default)]
    pub flows: Vec<Flow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    pub id: String,
    pub trigger: Trigger,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Argument {
    None,
    Optional,
    Required,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    Keyword {
        keyword: String,
        title: String,
        #[serde(default)]
        subtitle: String,
        argument: Argument,
    },
    Hotkey {
        shortcut: String,
    },
    /// The script prints results as JSON: `{"items": [{"title", "subtitle", "arg"}]}`.
    ScriptFilter {
        keyword: String,
        title: String,
        script: Script,
    },
    ListFilter {
        keyword: String,
        title: String,
        items: Vec<ListItem>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItem {
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub arg: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpreter {
    PowerShell,
    Cmd,
    Python,
    Node,
    Bash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Script {
    pub interpreter: Interpreter,
    pub source: String,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
}

const fn default_timeout() -> u64 {
    30
}

/// Text fields accept `{query}`, `{clipboard}`, `{date}`, `{time}` and `{var:name}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Step {
    OpenUrl {
        url: String,
    },
    OpenPath {
        path: String,
    },
    /// Its output becomes the `{query}` of the next step.
    RunScript {
        script: Script,
    },
    Transform {
        operation: Operation,
    },
    Replace {
        find: String,
        with: String,
    },
    SetVariable {
        name: String,
        value: String,
    },
    /// Stops the flow when the comparison is false.
    Condition {
        left: String,
        operator: Operator,
        right: String,
    },
    Delay {
        milliseconds: u64,
    },
    CopyText {
        text: String,
        paste: bool,
    },
    Notify {
        title: String,
        body: String,
    },
    WriteFile {
        path: String,
        text: String,
        append: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Trim,
    Uppercase,
    Lowercase,
    UrlEncode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    Equals,
    NotEquals,
    Contains,
}

impl Trigger {
    #[must_use]
    pub fn keyword(&self) -> Option<&str> {
        match self {
            Self::Keyword { keyword, .. }
            | Self::ScriptFilter { keyword, .. }
            | Self::ListFilter { keyword, .. } => Some(keyword),
            Self::Hotkey { .. } => None,
        }
    }
}

impl Workflow {
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::invalid("The workflow needs a name."));
        }
        let mut ids = std::collections::HashSet::new();
        for flow in &self.flows {
            if flow.id.is_empty() || !ids.insert(&flow.id) {
                return Err(Error::invalid("Every flow needs its own ID."));
            }
            match &flow.trigger {
                Trigger::Hotkey { shortcut } if shortcut.trim().is_empty() => {
                    return Err(Error::invalid("A hotkey trigger needs a shortcut."));
                }
                trigger => {
                    if trigger
                        .keyword()
                        .is_some_and(|k| k.is_empty() || k.contains(char::is_whitespace))
                    {
                        return Err(Error::invalid("A trigger needs a keyword without spaces."));
                    }
                }
            }
            if let Trigger::ScriptFilter { script, .. } = &flow.trigger {
                script.validate()?;
            }
            for step in &flow.steps {
                step.validate()?;
            }
        }
        Ok(())
    }
}

impl Script {
    fn validate(&self) -> Result<()> {
        if self.source.trim().is_empty() {
            return Err(Error::invalid("A script step is empty."));
        }
        if !(1..=3_600).contains(&self.timeout_seconds) {
            return Err(Error::invalid(
                "A script time limit must be 1 to 3600 seconds.",
            ));
        }
        Ok(())
    }
}

impl Step {
    fn validate(&self) -> Result<()> {
        match self {
            Self::RunScript { script } => script.validate(),
            // An address may be built entirely from a placeholder; it is checked again when run.
            Self::OpenUrl { url } if !url.starts_with('{') && !is_safe_url(url) => {
                Err(Error::invalid(format!(
                    "“{url}” is not a web address, such as https://example.com."
                )))
            }
            Self::OpenPath { path } | Self::WriteFile { path, .. } if path.trim().is_empty() => {
                Err(Error::invalid("A file step needs a path."))
            }
            Self::Replace { find, .. } if find.is_empty() => {
                Err(Error::invalid("A replace step needs text to find."))
            }
            Self::SetVariable { name, .. } if !is_variable_name(name) => Err(Error::invalid(
                "A variable name can use letters, digits and underscores only.",
            )),
            Self::Delay { milliseconds } if *milliseconds > 60_000 => {
                Err(Error::invalid("A delay can be at most 60 seconds."))
            }
            _ => Ok(()),
        }
    }
}

pub(crate) fn is_variable_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of everything, spelled the way the workflow editor sends it.
    #[test]
    fn reads_what_the_editor_sends() {
        let script = r#"{"interpreter":"power_shell","source":"1","timeout_seconds":30}"#;
        let json = format!(
            r#"{{"id":"","name":"All","description":"","enabled":true,"variables":{{}},"flows":[
            {{"id":"1","trigger":{{"type":"keyword","keyword":"k","title":"","subtitle":"","argument":"optional"}},"steps":[
                {{"type":"open_url","url":"https://e.com"}},{{"type":"open_path","path":"p"}},
                {{"type":"run_script","script":{script}}},{{"type":"transform","operation":"url_encode"}},
                {{"type":"replace","find":"a","with":""}},{{"type":"set_variable","name":"n","value":""}},
                {{"type":"condition","left":"","operator":"not_equals","right":""}},{{"type":"delay","milliseconds":5}},
                {{"type":"copy_text","text":"","paste":true}},{{"type":"notify","title":"","body":""}},
                {{"type":"write_file","path":"p","text":"","append":true}}]}},
            {{"id":"2","trigger":{{"type":"hotkey","shortcut":"Ctrl+1"}},"steps":[]}},
            {{"id":"3","trigger":{{"type":"script_filter","keyword":"s","title":"","script":{script}}},"steps":[]}},
            {{"id":"4","trigger":{{"type":"list_filter","keyword":"l","title":"","items":[{{"title":"","subtitle":"","arg":""}}]}},"steps":[]}}]}}"#
        );
        let workflow: Workflow = serde_json::from_str(&json).unwrap();
        workflow.validate().unwrap();
        for name in ["cmd", "python", "node", "bash"] {
            serde_json::from_str::<Interpreter>(&format!("\"{name}\"")).unwrap();
        }
    }
}

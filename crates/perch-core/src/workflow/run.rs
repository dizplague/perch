//! Executes the steps of a flow, and reads the results of script filters.

use std::{collections::BTreeMap, fs::OpenOptions, io::Write, path::Path, thread, time::Duration};

use serde::Deserialize;

use super::{
    Flow, Step, Workflow,
    model::{Operation, Operator, is_variable_name},
    script,
};
use crate::{
    Error, Result,
    error::IoContext,
    model::{Action, Content, Host, Icon, Item},
    template::{Context, expand},
    text::{is_safe_url, url_encode},
};

pub struct Environment<'a> {
    pub host: &'a dyn Host,
    pub folder: &'a Path,
    pub cache: &'a Path,
}

pub fn run(
    environment: &Environment,
    workflow: &Workflow,
    flow: &Flow,
    arg: &str,
    extra: &[(String, String)],
) -> Result<()> {
    let mut variables = workflow.variables.clone();
    variables.extend(extra.iter().cloned());
    let mut value = arg.to_owned();
    for step in &flow.steps {
        if !run_step(environment, step, &mut value, &mut variables)? {
            break;
        }
    }
    Ok(())
}

/// Returns `false` when the flow should stop.
fn run_step(
    environment: &Environment,
    step: &Step,
    value: &mut String,
    variables: &mut BTreeMap<String, String>,
) -> Result<bool> {
    let host = environment.host;
    let fill = |template: &str| {
        let clipboard = template
            .contains("{clipboard}")
            .then(|| host.clipboard_text())
            .flatten();
        let context = Context {
            query: value,
            clipboard: clipboard.as_deref(),
            variables: Some(variables),
        };
        expand(template, &context, chrono::Local::now())
    };
    match step {
        Step::OpenUrl { url } => {
            // Encode only what is inserted into an address, not an address that is the whole value.
            let url = if url.starts_with("{query}") {
                fill(url)
            } else {
                url.replace("{query}", &url_encode(value))
            };
            let url = fill(&url);
            if !is_safe_url(&url) {
                return Err(Error::invalid(format!("“{url}” is not a web address.")));
            }
            host.open_url(&url)?;
        }
        Step::OpenPath { path } => host.open_path(&fill(path))?,
        Step::RunScript { script } => {
            let list: Vec<_> = variables.clone().into_iter().collect();
            *value = script::run(&script::Run {
                script,
                arg: value,
                variables: &list,
                folder: environment.folder,
                cache: environment.cache,
                cancelled: &|| false,
            })?;
        }
        Step::Transform { operation } => {
            *value = match operation {
                Operation::Trim => value.trim().to_owned(),
                Operation::Uppercase => value.to_uppercase(),
                Operation::Lowercase => value.to_lowercase(),
                Operation::UrlEncode => url_encode(value),
            }
        }
        Step::Replace { find, with } => {
            let with = fill(with);
            *value = value.replace(find, &with);
        }
        Step::SetVariable {
            name,
            value: template,
        } => {
            let filled = fill(template);
            variables.insert(name.clone(), filled);
        }
        Step::Condition {
            left,
            operator,
            right,
        } => {
            let (left, right) = (fill(left), fill(right));
            return Ok(match operator {
                Operator::Equals => left == right,
                Operator::NotEquals => left != right,
                Operator::Contains => left.contains(&right),
            });
        }
        Step::Delay { milliseconds } => thread::sleep(Duration::from_millis(*milliseconds)),
        Step::CopyText { text, paste } => {
            let content = Content::Text(fill(text));
            if *paste {
                host.paste(&content)?;
            } else {
                host.copy(&content)?;
            }
        }
        Step::Notify { title, body } => host.notify(&fill(title), &fill(body))?,
        Step::WriteFile { path, text, append } => {
            let path = environment.folder.join(fill(path));
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .append(*append)
                .truncate(!*append)
                .open(&path)
                .at(&path)?;
            file.write_all(fill(text).as_bytes()).at(&path)?;
        }
    }
    Ok(true)
}

#[derive(Deserialize)]
struct FilterOutput {
    items: Vec<FilterItem>,
}

#[derive(Deserialize)]
struct FilterItem {
    title: String,
    #[serde(default)]
    subtitle: String,
    uid: Option<String>,
    arg: Option<String>,
    /// Text to put in the search field when the item cannot be run.
    autocomplete: Option<String>,
    #[serde(default = "yes")]
    valid: bool,
    #[serde(default)]
    variables: BTreeMap<String, String>,
}

const fn yes() -> bool {
    true
}

/// Turns the output of a script filter into items.
pub fn parse_filter(output: &str, workflow: &Workflow, flow: &Flow) -> Result<Vec<Item>> {
    let output: FilterOutput = serde_json::from_str(output)
        .map_err(|e| Error::Script(format!("it did not print valid results ({e}).")))?;
    let keyword = flow.trigger.keyword().unwrap_or_default();
    Ok(output
        .items
        .into_iter()
        .take(200)
        .enumerate()
        .map(|(index, item)| Item {
            id: format!(
                "flow:{}/{}/{}",
                workflow.id,
                flow.id,
                item.uid
                    .unwrap_or_else(|| format!("{index}-{}", item.title))
            ),
            title: item.title,
            subtitle: item.subtitle,
            icon: Icon::Symbol("workflow"),
            action: if item.valid {
                Action::RunFlow {
                    workflow: workflow.id.clone(),
                    flow: flow.id.clone(),
                    arg: item.arg.unwrap_or_default(),
                    variables: item
                        .variables
                        .into_iter()
                        .filter(|(name, _)| is_variable_name(name))
                        .collect(),
                }
            } else {
                item.autocomplete.map_or(Action::None, |text| {
                    Action::SetQuery(format!("{keyword} {text}"))
                })
            },
        })
        .collect())
}

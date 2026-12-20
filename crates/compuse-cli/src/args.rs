use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq)]
pub struct Arguments {
    pub command: String,
    pub options: HashMap<String, Vec<String>>,
    pub positional: Vec<String>,
}

const FLAGS: [&str; 17] = [
    "help",
    "dry-run",
    "trust",
    "persist",
    "notify",
    "prepare",
    "tray",
    "gui-confirm",
    "open",
    "trace",
    "stream",
    "panel-run",
    "vision-first",
    "live",
    "offline",
    "fireworks",
    "quiet",
];

impl Arguments {
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut iterator = arguments.into_iter();
        let command = iterator.next().unwrap_or_else(|| "help".to_owned());
        let mut options: HashMap<String, Vec<String>> = HashMap::new();
        let mut positional = Vec::new();
        while let Some(argument) = iterator.next() {
            if argument == "--" {
                positional.extend(iterator.by_ref());
                break;
            }
            if let Some(name) = argument.strip_prefix("--") {
                if let Some((name, value)) = name.split_once('=') {
                    options
                        .entry(name.to_owned())
                        .or_default()
                        .push(value.to_owned());
                } else if FLAGS.contains(&name) {
                    options
                        .entry(name.to_owned())
                        .or_default()
                        .push(String::new());
                } else {
                    let value = iterator
                        .next()
                        .ok_or_else(|| format!("--{name} needs a value"))?;
                    options.entry(name.to_owned()).or_default().push(value);
                }
            } else {
                positional.push(argument);
            }
        }
        Ok(Self {
            command,
            options,
            positional,
        })
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.options
            .get(name)
            .and_then(|values| values.last())
            .map(String::as_str)
    }

    pub fn values(&self, name: &str) -> Vec<String> {
        self.options.get(name).cloned().unwrap_or_default()
    }

    pub fn number(&self, name: &str) -> Result<Option<u64>, String> {
        self.value(name)
            .map(|value| {
                value
                    .parse()
                    .map_err(|_| format!("--{name} must be a whole number"))
            })
            .transpose()
    }
}

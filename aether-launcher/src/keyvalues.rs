use std::fs::File;
use std::io::{self, Read};
use std::iter::Peekable;
use std::path::Path;
use std::str::Chars;

pub type Object = Vec<(String, Value)>;

pub enum Value {
    Text(String),
    Object(Object),
}

pub fn entries<'a>(object: &'a Object, key: &str) -> Option<&'a Object> {
    object.iter().find_map(|(name, value)| match value {
        Value::Object(entries) if name.eq_ignore_ascii_case(key) => Some(entries),
        _ => None,
    })
}

pub fn field<'a>(object: &'a Object, key: &str) -> Option<&'a str> {
    object.iter().find_map(|(name, value)| match value {
        Value::Text(text) if name.eq_ignore_ascii_case(key) => Some(text.as_str()),
        _ => None,
    })
}

pub fn read(path: &Path) -> io::Result<Object> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut text = String::new();
    File::open(path)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)?;
    object(
        &mut text.trim_start_matches('\u{feff}').chars().peekable(),
        0,
    )
    .filter(|_| text.len() as u64 <= LIMIT)
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Metadata Steam tidak valid."))
}

fn skip_space(input: &mut Peekable<Chars<'_>>) {
    loop {
        while input.peek().is_some_and(|c| c.is_whitespace()) {
            input.next();
        }
        let mut next = input.clone();
        if next.next() != Some('/') || next.next() != Some('/') {
            return;
        }
        for c in input.by_ref() {
            if c == '\n' {
                break;
            }
        }
    }
}

fn string(input: &mut Peekable<Chars<'_>>) -> Option<String> {
    let mut value = String::new();
    if input.peek() == Some(&'"') {
        input.next();
        while let Some(c) = input.next() {
            match c {
                '"' => return Some(value),
                '\\' if matches!(input.peek(), Some('\\' | '"')) => value.push(input.next()?),
                _ => value.push(c),
            }
        }
        return None;
    }
    while let Some(c) = input.next_if(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | '"')) {
        value.push(c);
    }
    (!value.is_empty()).then_some(value)
}

fn object(input: &mut Peekable<Chars<'_>>, depth: usize) -> Option<Object> {
    if depth > 32 {
        return None;
    }
    let mut result = Vec::new();
    loop {
        skip_space(input);
        match input.peek() {
            None => return (depth == 0).then_some(result),
            Some('}') => {
                input.next();
                return (depth > 0).then_some(result);
            }
            _ => {}
        }
        let key = string(input)?;
        skip_space(input);
        let value = if input.next_if_eq(&'{').is_some() {
            Value::Object(object(input, depth + 1)?)
        } else {
            Value::Text(string(input)?)
        };
        result.push((key, value));
    }
}

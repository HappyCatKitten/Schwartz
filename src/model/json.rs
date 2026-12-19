//! Strict JSON for the metadata chunk. Bound the tree before allocating nested containers.
use super::Load;
use std::collections::BTreeMap;
use std::str::Chars;

pub(super) enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

impl Value {
    pub fn get(&self, key: &str) -> Load<Option<&Self>> {
        match self {
            Self::Object(fields) => Ok(fields.get(key)),
            _ => Err(format!("expected an object containing {key}")),
        }
    }

    pub fn required(&self, key: &str) -> Load<&Self> {
        self.get(key)?.ok_or_else(|| format!("missing {key}"))
    }

    pub fn array(&self) -> Load<&[Self]> {
        match self {
            Self::Array(items) => Ok(items),
            _ => Err("expected an array".into()),
        }
    }

    pub fn items(&self, key: &str) -> Load<&[Self]> {
        self.get(key)?.map_or(Ok(&[]), Self::array)
    }

    pub fn item(&self, key: &str, index: usize) -> Load<&Self> {
        self.required(key)?
            .array()?
            .get(index)
            .ok_or_else(|| format!("{key}[{index}] out of range"))
    }

    pub fn text(&self) -> Load<&str> {
        match self {
            Self::Text(value) => Ok(value),
            _ => Err("expected a string".into()),
        }
    }

    pub fn boolean(&self) -> Load<bool> {
        match self {
            Self::Bool(value) => Ok(*value),
            _ => Err("expected a boolean".into()),
        }
    }

    pub fn index(&self) -> Load<usize> {
        match self {
            Self::Number(x) if *x >= 0. && *x <= u32::MAX as f64 && x.fract() == 0. => {
                Ok(*x as usize)
            }
            _ => Err("expected a nonnegative 32-bit integer".into()),
        }
    }

    pub fn index_or(&self, key: &str, default: usize) -> Load<usize> {
        self.get(key)?.map_or(Ok(default), Self::index)
    }

    pub fn numbers<const N: usize>(&self) -> Load<[f32; N]> {
        let items = self.array()?;
        if items.len() != N {
            return Err(format!("expected {N} numbers"));
        }
        let mut result = [0.; N];
        for (dst, item) in result.iter_mut().zip(items) {
            match item {
                Self::Number(n) if (*n as f32).is_finite() => *dst = *n as f32,
                _ => return Err("expected a finite float".into()),
            }
        }
        Ok(result)
    }
}

pub(super) fn parse(bytes: &[u8]) -> Load<Value> {
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("JSON chunk exceeds 8 MiB".into());
    }
    let source = std::str::from_utf8(bytes).map_err(|_| "JSON is not UTF-8")?;
    let mut parser = Parser {
        input: source.chars(),
        remaining: 262_144,
    };
    let value = parser.value(0).map_err(|reason| {
        let offset = source.len() - parser.input.as_str().len();
        format!("JSON byte {offset}: {reason}")
    })?;
    parser.whitespace();
    if parser.peek().is_some() {
        return Err("trailing data in JSON chunk".into());
    }
    Ok(value)
}

struct Parser<'s> {
    input: Chars<'s>,
    remaining: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.input.clone().next()
    }

    fn take(&mut self, ch: char) -> bool {
        if self.peek() == Some(ch) {
            self.input.next();
            true
        } else {
            false
        }
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.input.next();
        }
    }

    fn value(&mut self, depth: usize) -> Load<Value> {
        if depth > 64 || self.remaining == 0 {
            return Err("JSON nesting or value limit exceeded".into());
        }
        self.remaining -= 1;
        self.whitespace();
        match self.peek() {
            Some('{') => {
                let mut fields = BTreeMap::new();
                self.container('}', |parser| {
                    let key = parser.string()?;
                    parser.whitespace();
                    if !parser.take(':') {
                        return Err("expected ':'".into());
                    }
                    if fields.insert(key, parser.value(depth + 1)?).is_some() {
                        return Err("duplicate object key".into());
                    }
                    Ok(())
                })?;
                Ok(Value::Object(fields))
            }
            Some('[') => {
                let mut items = Vec::new();
                self.container(']', |parser| {
                    items.push(parser.value(depth + 1)?);
                    Ok(())
                })?;
                Ok(Value::Array(items))
            }
            Some('"') => self.string().map(Value::Text),
            Some('-' | '0'..='9') => self.number(),
            Some('n') => self.literal("null", Value::Null),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('t') => self.literal("true", Value::Bool(true)),
            _ => Err("expected a JSON value".into()),
        }
    }

    fn container(&mut self, end: char, mut read: impl FnMut(&mut Self) -> Load<()>) -> Load<()> {
        self.input.next();
        self.whitespace();
        if self.take(end) {
            return Ok(());
        }
        loop {
            read(self)?;
            self.whitespace();
            if self.take(end) {
                return Ok(());
            }
            if !self.take(',') {
                return Err(format!("expected ',' or '{end}'"));
            }
            self.whitespace();
        }
    }

    fn literal(&mut self, text: &str, value: Value) -> Load<Value> {
        if text.chars().all(|c| self.take(c)) {
            Ok(value)
        } else {
            Err("invalid literal".into())
        }
    }

    fn digits(&mut self) -> Load<()> {
        if !matches!(self.peek(), Some('0'..='9')) {
            return Err("expected a digit".into());
        }
        while matches!(self.peek(), Some('0'..='9')) {
            self.input.next();
        }
        Ok(())
    }

    fn number(&mut self) -> Load<Value> {
        let start = self.input.as_str();
        self.take('-');
        if !self.take('0') {
            self.digits()?;
        }
        if self.take('.') {
            self.digits()?;
        }
        if self.take('e') || self.take('E') {
            if !self.take('+') {
                self.take('-');
            }
            self.digits()?;
        }
        let token = &start[..start.len() - self.input.as_str().len()];
        match token.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Value::Number(n)),
            _ => Err("number outside supported range".into()),
        }
    }

    fn string(&mut self) -> Load<String> {
        if !self.take('"') {
            return Err("expected a string".into());
        }
        let mut text = String::new();
        while let Some(c) = self.input.next() {
            match c {
                '"' => return Ok(text),
                '\\' => text.push(match self.input.next() {
                    Some(c @ ('"' | '/' | '\\')) => c,
                    Some('b') => '\x08',
                    Some('f') => '\x0c',
                    Some('n') => '\n',
                    Some('r') => '\r',
                    Some('t') => '\t',
                    Some('u') => self.unicode_escape()?,
                    _ => return Err("invalid string escape".into()),
                }),
                '\0'..='\x1f' => return Err("control character in string".into()),
                _ => text.push(c),
            }
        }
        Err("unterminated string".into())
    }

    fn hex16(&mut self) -> Load<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self
                .input
                .next()
                .and_then(|c| c.to_digit(16))
                .ok_or("expected four hexadecimal digits")?;
            value = (value << 4) + digit;
        }
        Ok(value)
    }

    fn unicode_escape(&mut self) -> Load<char> {
        let mut code = self.hex16()?;
        if (0xd800..=0xdbff).contains(&code) {
            if !self.take('\\') || !self.take('u') {
                return Err("missing low surrogate".into());
            }
            let low = self.hex16()?;
            if !(0xdc00..=0xdfff).contains(&low) {
                return Err("invalid low surrogate".into());
            }
            code = 0x10000 + ((code - 0xd800) << 10) + low - 0xdc00;
        }
        char::from_u32(code).ok_or_else(|| "invalid Unicode scalar".into())
    }
}

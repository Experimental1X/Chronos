//! A small, dependency-free parser for the XAML subset used by this crate.
//!
//! The loader understands exactly what the templates in `src/ui/xaml` need:
//!
//! * elements with attributes (`<Grid Height="48">`)
//! * self-closing elements (`<TextBlock Text="hi" />`)
//! * nested elements and text content
//! * XML comments and the XML prolog
//!
//! It deliberately does **not** implement the full XAML grammar: there are no
//! resources, no markup extensions, no `x:Bind`, no styles and no
//! `DataTemplate`. Keeping the subset small is what makes the loader
//! testable and the templates reviewable.
//!
//! The grammar is a strict subset of WinUI XAML, so a template written here
//! can be handed to `Microsoft.UI.Xaml.Markup.XamlReader` unchanged once the
//! raw Windows App SDK projection is available.

use thiserror::Error;

use crate::ui::node::UiNode;

/// Errors produced while parsing a template.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum XamlError {
    /// The document contained no elements.
    #[error("the document is empty")]
    EmptyDocument,

    /// More than one root element was found.
    #[error("the document has more than one root element")]
    MultipleRoots,

    /// An element was never closed.
    #[error("element <{0}> is never closed")]
    UnclosedElement(String),

    /// A closing tag did not match the open element.
    #[error("closing tag </{0}> does not match the open element")]
    MismatchedTag(String),

    /// A tag could not be parsed.
    #[error("malformed tag <{0}>")]
    MalformedTag(String),

    /// An attribute could not be parsed.
    #[error("malformed attribute in <{0}>")]
    MalformedAttribute(String),
}

/// Parses a XAML document into a [`UiNode`] tree.
pub fn parse(source: &str) -> Result<UiNode, XamlError> {
    let mut parser = Parser {
        chars: source.chars().collect(),
        position: 0,
    };

    parser.skip_trivia();
    if parser.peek().is_none() {
        return Err(XamlError::EmptyDocument);
    }

    let root = parser.parse_element()?;
    parser.skip_trivia();

    if parser.peek().is_some() {
        return Err(XamlError::MultipleRoots);
    }

    Ok(root)
}

/// A recursive-descent scanner over the document characters.
struct Parser {
    chars: Vec<char>,
    position: usize,
}

impl Parser {
    /// Returns the character at the cursor without consuming it.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    /// Returns the character `offset` positions ahead of the cursor.
    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.position + offset).copied()
    }

    /// Consumes the next character if it matches `expected`.
    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    /// Skips whitespace.
    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.position += 1;
        }
    }

    /// Returns `true` when the cursor is at `prefix`.
    fn at(&self, prefix: &str) -> bool {
        prefix
            .chars()
            .enumerate()
            .all(|(offset, expected)| self.peek_at(offset) == Some(expected))
    }

    /// Skips whitespace, comments, the XML prolog and doctype declarations.
    fn skip_trivia(&mut self) {
        loop {
            self.skip_whitespace();

            if self.at("<!--") {
                self.skip_until("-->");
                continue;
            }
            if self.at("<?") {
                self.skip_until("?>");
                continue;
            }
            if self.at("<!") {
                self.skip_until(">");
                continue;
            }
            return;
        }
    }

    /// Advances the cursor past `needle`, or to the end of the document.
    fn skip_until(&mut self, needle: &str) {
        while self.position < self.chars.len() {
            if self.at(needle) {
                self.position += needle.chars().count();
                return;
            }
            self.position += 1;
        }
    }

    /// Parses a single element, including its attributes and children.
    fn parse_element(&mut self) -> Result<UiNode, XamlError> {
        if !self.eat('<') {
            return Err(XamlError::MalformedTag("".to_string()));
        }

        let name = self.read_name();
        if name.is_empty() {
            return Err(XamlError::MalformedTag("".to_string()));
        }

        let attributes = self.parse_attributes(&name)?;
        let self_closing = attributes.self_closing;

        let mut node = UiNode::new(name.clone());
        node.attributes = attributes.values;

        if !self_closing {
            let (children, text) = self.parse_children(&name)?;
            node.children = children;
            node.text = text;
        }

        Ok(node)
    }

    /// Parses the attribute list of an open tag.
    fn parse_attributes(&mut self, element: &str) -> Result<ParsedAttributes, XamlError> {
        let mut values = Vec::new();

        loop {
            self.skip_whitespace();

            if self.eat('>') {
                return Ok(ParsedAttributes {
                    values,
                    self_closing: false,
                });
            }

            if self.peek() == Some('/') && self.peek_at(1) == Some('>') {
                self.position += 2;
                return Ok(ParsedAttributes {
                    values,
                    self_closing: true,
                });
            }

            let name = self.read_name();
            if name.is_empty() {
                return Err(XamlError::MalformedAttribute(element.to_string()));
            }

            self.skip_whitespace();

            let value = if self.eat('=') {
                self.skip_whitespace();
                self.read_quoted_value(element)?
            } else {
                String::new()
            };

            values.push((name, value));
        }
    }

    /// Reads a quoted attribute value.
    fn read_quoted_value(&mut self, element: &str) -> Result<String, XamlError> {
        let quote = match self.peek() {
            Some('"') => '"',
            Some('\'') => '\'',
            _ => return Err(XamlError::MalformedAttribute(element.to_string())),
        };
        self.position += 1;

        let mut value = String::new();
        loop {
            match self.peek() {
                None => return Err(XamlError::MalformedAttribute(element.to_string())),
                Some(c) if c == quote => {
                    self.position += 1;
                    return Ok(value);
                }
                Some(c) => {
                    value.push(c);
                    self.position += 1;
                }
            }
        }
    }

    /// Reads an element or attribute name.
    fn read_name(&mut self) -> String {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == '=' || c == '>' || c == '/' || c == '<' {
                break;
            }
            name.push(c);
            self.position += 1;
        }
        name
    }

    /// Parses the children of an element until its closing tag.
    fn parse_children(
        &mut self,
        element: &str,
    ) -> Result<(Vec<UiNode>, Option<String>), XamlError> {
        let mut children = Vec::new();
        let mut text = String::new();

        loop {
            // Accumulate text content up to the next tag.
            let text_start = self.position;
            while let Some(c) = self.peek() {
                if c == '<' {
                    break;
                }
                self.position += 1;
            }
            if self.position > text_start {
                let chunk: String = self.chars[text_start..self.position].iter().collect();
                let trimmed = chunk.trim();
                if !trimmed.is_empty() {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(trimmed);
                }
            }

            if self.at("</") {
                self.position += 2;
                let closing = self.read_name();
                self.skip_whitespace();
                self.eat('>');
                if closing != element {
                    return Err(XamlError::MismatchedTag(closing));
                }
                let text = if text.is_empty() { None } else { Some(text) };
                return Ok((children, text));
            }

            if self.at("<!--") {
                self.skip_until("-->");
                continue;
            }

            if self.peek().is_none() {
                return Err(XamlError::UnclosedElement(element.to_string()));
            }

            children.push(self.parse_element()?);
        }
    }
}

/// The result of parsing an open tag.
struct ParsedAttributes {
    values: Vec<(String, String)>,
    self_closing: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_self_closing_elements() {
        let node = parse(r#"<TextBlock Text="hello" FontSize="12" />"#).expect("parse");
        assert_eq!(node.element, "TextBlock");
        assert_eq!(node.attr("Text"), Some("hello"));
        assert_eq!(node.attr("FontSize"), Some("12"));
        assert!(node.children.is_empty());
    }

    #[test]
    fn parses_nested_elements() {
        let node = parse(
            r#"<Grid><StackPanel Orientation="Horizontal"><TextBlock Text="a"/></StackPanel></Grid>"#,
        )
        .expect("parse");
        assert_eq!(node.element, "Grid");
        assert_eq!(node.children.len(), 1);
        assert_eq!(node.children[0].element, "StackPanel");
        assert_eq!(node.children[0].children[0].attr("Text"), Some("a"));
    }

    #[test]
    fn captures_text_content() {
        let node = parse("<Button>Open</Button>").expect("parse");
        assert_eq!(node.text(), Some("Open"));
    }

    #[test]
    fn skips_comments_and_prolog() {
        let node = parse("<?xml version=\"1.0\"?><!-- note --><Grid/>").expect("parse");
        assert_eq!(node.element, "Grid");
    }

    #[test]
    fn rejects_mismatched_tags() {
        assert!(matches!(
            parse("<Grid><StackPanel></Grid></StackPanel>"),
            Err(XamlError::MismatchedTag(_))
        ));
    }

    #[test]
    fn rejects_unclosed_elements() {
        assert!(matches!(
            parse("<Grid><StackPanel></StackPanel>"),
            Err(XamlError::UnclosedElement(_))
        ));
    }

    #[test]
    fn supports_single_quoted_values() {
        let node = parse("<TextBlock Text='hi'/>").expect("parse");
        assert_eq!(node.attr("Text"), Some("hi"));
    }
}
